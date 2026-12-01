package strip

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"os"
	"regexp"
	"strings"
	"time"

	authclient "forgejo.romaine.life/romaine-life/auth-client"
	"forgejo.romaine.life/romaine-life/netclient"
)

var ticketRE = regexp.MustCompile(`^(?:[0-9]{1,7}|[A-Z][A-Z0-9_]{0,9}-[0-9]{1,7})$`)

// openProject calls the home OpenProject's API as this machine; a test replaces it.
var openProject = func(method, path string, body, out any) error {
	credentials, err := authclient.ReadOpenProjectCredentials(context.Background())
	if err != nil {
		return err
	}
	var payload bytes.Buffer
	if body != nil {
		if err := json.NewEncoder(&payload).Encode(body); err != nil {
			return err
		}
	}
	req, err := http.NewRequest(method, authclient.OpenProjectURL+"/api/v3"+path, &payload)
	if err != nil {
		return err
	}
	req.Header.Set("Authorization", "Bearer "+credentials.Token)
	req.Header.Set("Content-Type", "application/json")
	res, err := netclient.Client().Do(req)
	if err != nil {
		return err
	}
	defer res.Body.Close()
	if res.StatusCode < 200 || res.StatusCode > 299 {
		return refusal(res)
	}
	if out == nil { // a DELETE answers 204 with no body
		return nil
	}
	return json.NewDecoder(res.Body).Decode(out)
}

// refusal is a failed call's error with OpenProject's own reason, which its
// API v3 error body gives as a message, and for a request breaking several
// rules as one message per rule: the status alone ("422 Unprocessable
// Entity") says nothing of what to change.
func refusal(res *http.Response) error {
	var body struct {
		Message  string `json:"message"`
		Embedded struct {
			Errors []struct {
				Message string `json:"message"`
			} `json:"errors"`
		} `json:"_embedded"`
	}
	if json.NewDecoder(io.LimitReader(res.Body, 1<<20)).Decode(&body) != nil || body.Message == "" {
		return fmt.Errorf("OpenProject: %s", res.Status)
	}
	var reasons []string
	for _, e := range body.Embedded.Errors {
		if e.Message != "" {
			reasons = append(reasons, e.Message)
		}
	}
	if len(reasons) == 0 {
		reasons = []string{body.Message}
	}
	return fmt.Errorf("OpenProject: %s: %s", res.Status, strings.Join(reasons, " "))
}

type workPackage struct {
	ID          int    `json:"id"`
	DisplayID   string `json:"displayId"`
	Subject     string `json:"subject"`
	Description struct {
		Raw string `json:"raw"`
	} `json:"description"`
	Links struct {
		Status, Assignee, Priority, Project struct {
			Title string `json:"title"`
		}
	} `json:"_links"`
	Embedded struct {
		Status struct {
			IsClosed bool `json:"isClosed"`
		} `json:"status"`
	} `json:"_embedded"`
}

func (wp workPackage) ticket() *Ticket {
	t := &Ticket{ID: fmt.Sprint(wp.ID), Key: wp.DisplayID, Title: wp.Subject, Seen: time.Now().Unix()}
	t.Info.Status = wp.Links.Status.Title
	t.Info.Assignee = wp.Links.Assignee.Title
	t.Info.Priority = wp.Links.Priority.Title
	t.Info.Project = wp.Links.Project.Title
	t.Info.Description = wp.Description.Raw
	return t
}

// LinearTickets says this is a work machine (STRIP_TICKETS=linear): its tickets are
// Linear's, and it never reaches the home OpenProject.
func LinearTickets() bool { return os.Getenv("STRIP_TICKETS") == "linear" }

// ReadLinearTicket looks a ticket up in Linear; the command sets it from the pr tools,
// which hold the Linear session.
var ReadLinearTicket func(id string) (*Ticket, error)

func ReadTicket(home, id string) (*Ticket, error) {
	if LinearTickets() {
		if ReadLinearTicket == nil {
			return nil, errors.New("no Linear ticket reader")
		}
		return ReadLinearTicket(id)
	}
	if !ticketRE.MatchString(id) {
		return nil, fmt.Errorf("invalid work package id %q", id)
	}
	var wp workPackage
	if err := openProject("GET", "/work_packages/"+id, nil, &wp); err != nil {
		return nil, err
	}
	return wp.ticket(), nil
}
