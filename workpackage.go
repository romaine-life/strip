package strip

// The work-item-management command's calls (AGT-12): reading a work package, commenting on it, and changing
// its subject, status, project or description, the OpenProject calls sessions made by hand
// most often. Statuses and projects are taken by name and the lock version is read here, so
// a session never looks them up itself.

import (
	"encoding/json"
	"errors"
	"fmt"
	"strings"
	"time"
)

// WorkPackageView is a work package as work-item-management show prints it.
type WorkPackageView struct {
	Key, URL, Subject, Project, Type, Status, Assignee string
	Description, Brief                                 string
	Relations                                          []Relation
	Comments                                           []Comment
}

// Relation is one link from this work package to another, named from this side: AGT-9
// "blocks" AGT-12 shows on AGT-12 as "blocked by AGT-9".
type Relation struct {
	Kind, Key, Subject string
}

type relations struct {
	Embedded struct {
		Elements []struct {
			Type        string `json:"type"`
			ReverseType string `json:"reverseType"`
			Links       struct {
				From, To struct {
					Href  string `json:"href"`
					Title string `json:"title"`
				}
			} `json:"_links"`
		} `json:"elements"`
	} `json:"_embedded"`
}

// relationsOf is every link work package number has, either way round, with the other
// side's project-based ID, which the link itself carries only as a number.
func relationsOf(number int) ([]Relation, error) {
	var all relations
	if err := openProject("GET", fmt.Sprintf("/work_packages/%d/relations", number), nil, &all); err != nil {
		return nil, err
	}
	self := fmt.Sprintf("/api/v3/work_packages/%d", number)
	var out []Relation
	for _, r := range all.Embedded.Elements {
		kind, other := r.Type, r.Links.To
		if r.Links.To.Href == self {
			kind, other = r.ReverseType, r.Links.From
		}
		kind = strings.ReplaceAll(kind, "_", " ")
		key := strings.TrimPrefix(other.Href, "/api/v3/work_packages/")
		var wp struct {
			DisplayID string `json:"displayId"`
		}
		if openProject("GET", strings.TrimPrefix(other.Href, "/api/v3"), nil, &wp) == nil && wp.DisplayID != "" {
			key = wp.DisplayID
		}
		out = append(out, Relation{Kind: kind, Key: key, Subject: other.Title})
	}
	return out, nil
}

// Comment is one comment in a work package's history.
type Comment struct {
	Number int // what work-item-management comment --edit takes
	At     time.Time
	Author string
	Text   string
}

type activities struct {
	Embedded struct {
		Elements []struct {
			Comment struct {
				Raw string `json:"raw"`
			} `json:"comment"`
			ID        int       `json:"id"`
			CreatedAt time.Time `json:"createdAt"`
			Links     struct {
				User struct {
					Href string `json:"href"`
				} `json:"user"`
			} `json:"_links"`
		} `json:"elements"`
	} `json:"_embedded"`
}

// CheckWorkPackageID says why id isn't a work package's ID, or nil.
func CheckWorkPackageID(id string) error { return checkID(id) }

func checkID(id string) error {
	if !ticketRE.MatchString(id) {
		return notAnID(id, fmt.Errorf("invalid work package id %q: give its project-based ID, such as AGT-12", id))
	}
	return nil
}

// notAnID is err, given for id, which isn't a work package's ID, as the person reads it.
func notAnID(id string, err error) error {
	return Troubled(fmt.Sprintf("%q isn't a work package's ID, which is like AGT-12", id), err)
}

// ShowWorkPackage reads a work package, its Brief when it has one, its links to other work
// packages, and with comments its comment history, oldest first.
func ShowWorkPackage(id string, comments bool) (WorkPackageView, error) {
	if err := checkID(id); err != nil {
		return WorkPackageView{}, err
	}
	var raw map[string]json.RawMessage
	if err := openProject("GET", "/work_packages/"+id, nil, &raw); err != nil {
		return WorkPackageView{}, err
	}
	b, _ := json.Marshal(raw)
	var wp struct {
		ID          int    `json:"id"`
		DisplayID   string `json:"displayId"`
		Subject     string `json:"subject"`
		Description struct {
			Raw string `json:"raw"`
		} `json:"description"`
		Links struct {
			Status, Assignee, Project, Type struct {
				Title string `json:"title"`
			}
			Schema struct {
				Href string `json:"href"`
			} `json:"schema"`
		} `json:"_links"`
	}
	if err := json.Unmarshal(b, &wp); err != nil {
		return WorkPackageView{}, err
	}
	v := WorkPackageView{Key: wp.DisplayID, Subject: wp.Subject, Project: wp.Links.Project.Title,
		Type: wp.Links.Type.Title, Status: wp.Links.Status.Title, Assignee: wp.Links.Assignee.Title,
		Description: strings.TrimSpace(wp.Description.Raw)}
	v.URL = TicketURL(Ticket{ID: fmt.Sprint(wp.ID), Key: wp.DisplayID})
	var err error
	if v.Relations, err = relationsOf(wp.ID); err != nil {
		return v, err
	}
	if field, err := briefField(wp.Links.Schema.Href); err == nil {
		var brief struct {
			Raw string `json:"raw"`
		}
		if value, ok := raw[field]; ok && string(value) != "null" && json.Unmarshal(value, &brief) == nil {
			v.Brief = strings.TrimSpace(brief.Raw)
		}
	}
	if comments {
		var history activities
		if err := openProject("GET", "/work_packages/"+id+"/activities", nil, &history); err != nil {
			return v, err
		}
		names := map[string]string{} // an activity links its author without naming them
		for _, a := range history.Embedded.Elements {
			text := strings.TrimSpace(a.Comment.Raw)
			if text == "" {
				continue
			}
			href := a.Links.User.Href
			if _, ok := names[href]; !ok && href != "" {
				var user struct {
					Name string `json:"name"`
				}
				if openProject("GET", strings.TrimPrefix(href, "/api/v3"), nil, &user) == nil {
					names[href] = user.Name
				}
			}
			author := names[href]
			if author == "" {
				author = "someone"
			}
			v.Comments = append(v.Comments, Comment{Number: a.ID, At: a.CreatedAt, Author: author, Text: text})
		}
	}
	return v, nil
}

// String is the view as work-item-management show prints it.
func (v WorkPackageView) String() string {
	var b strings.Builder
	fmt.Fprintf(&b, "%s  %s\n%s\n", v.Key, v.Subject, v.URL)
	assignee := v.Assignee
	if assignee == "" {
		assignee = "nobody"
	}
	fmt.Fprintf(&b, "Project: %s · Type: %s · Status: %s · Assignee: %s\n", v.Project, v.Type, v.Status, assignee)
	if v.Description != "" {
		fmt.Fprintf(&b, "\nDescription:\n%s\n", v.Description)
	}
	if v.Brief != "" {
		fmt.Fprintf(&b, "\nBrief:\n%s\n", v.Brief)
	}
	if v.Relations != nil {
		b.WriteString("\nRelations:\n")
		for _, r := range v.Relations {
			fmt.Fprintf(&b, "%s %s  %s\n", r.Kind, r.Key, r.Subject)
		}
	}
	if v.Comments != nil {
		fmt.Fprintf(&b, "\nComments (%d):\n", len(v.Comments))
		for _, c := range v.Comments {
			fmt.Fprintf(&b, "\n#%d  %s, %s:\n%s\n", c.Number, c.At.Local().Format("2006-01-02 15:04"), c.Author, c.Text)
		}
	}
	return b.String()
}

// CommentWorkPackage adds a comment, in markdown.
func CommentWorkPackage(id, text string) error {
	if err := checkID(id); err != nil {
		return err
	}
	if text = strings.TrimSpace(text); text == "" {
		return errors.New("the comment is empty")
	}
	var done struct{}
	return openProject("POST", "/work_packages/"+id+"/activities", map[string]any{
		"comment": map[string]string{"format": "markdown", "raw": text},
	}, &done)
}

// WorkPackageChange is what work-item-management set changes; an empty field is left as it is.
type WorkPackageChange struct {
	Subject, Status, Project, Description, Brief string
}

// SetWorkPackage applies the change, naming the status and project as people do, and
// gives the work package as it is afterwards, and whether OpenProject counts its status
// as closed.
func SetWorkPackage(id string, c WorkPackageChange) (*Ticket, bool, error) {
	if err := checkID(id); err != nil {
		return nil, false, err
	}
	if c == (WorkPackageChange{}) {
		return nil, false, errors.New("nothing to change: give --subject, --status, --project, --description or --brief")
	}
	body := map[string]any{}
	links := map[string]any{}
	if s := strings.TrimSpace(c.Subject); s != "" {
		body["subject"] = s
	}
	if c.Description != "" {
		body["description"] = map[string]string{"format": "markdown", "raw": strings.TrimSpace(c.Description)}
	}
	if c.Status != "" {
		href, err := statusHref(c.Status)
		if err != nil {
			return nil, false, err
		}
		links["status"] = map[string]string{"href": href}
	}
	if c.Project != "" {
		href, err := projectHref(c.Project)
		if err != nil {
			return nil, false, err
		}
		links["project"] = map[string]string{"href": href}
	}
	if len(links) > 0 {
		body["_links"] = links
	}
	var current struct {
		LockVersion int `json:"lockVersion"`
		Links       struct {
			Schema struct {
				Href string `json:"href"`
			} `json:"schema"`
		} `json:"_links"`
	}
	if err := openProject("GET", "/work_packages/"+id, nil, &current); err != nil {
		return nil, false, err
	}
	body["lockVersion"] = current.LockVersion
	// The Brief field is a custom field whose API name the work package's schema gives.
	if b := strings.TrimSpace(c.Brief); b != "" {
		field, err := briefField(current.Links.Schema.Href)
		if err != nil {
			return nil, false, err
		}
		body[field] = map[string]string{"format": "markdown", "raw": b}
	}
	var wp workPackage
	if err := openProject("PATCH", "/work_packages/"+id, body, &wp); err != nil {
		return nil, false, err
	}
	return wp.ticket(), wp.Embedded.Status.IsClosed, nil
}

// WorkPackageStatus reads the work package, and whether OpenProject counts its status as
// closed.
func WorkPackageStatus(id string) (*Ticket, bool, error) {
	if err := checkID(id); err != nil {
		return nil, false, err
	}
	var wp workPackage
	if err := openProject("GET", "/work_packages/"+id, nil, &wp); err != nil {
		return nil, false, err
	}
	return wp.ticket(), wp.Embedded.Status.IsClosed, nil
}

// statusHref is the status with this name, in any case.
func statusHref(name string) (string, error) {
	var statuses struct {
		Embedded struct {
			Elements []struct {
				Name  string `json:"name"`
				Links struct {
					Self struct {
						Href string `json:"href"`
					} `json:"self"`
				} `json:"_links"`
			} `json:"elements"`
		} `json:"_embedded"`
	}
	if err := openProject("GET", "/statuses", nil, &statuses); err != nil {
		return "", err
	}
	var names []string
	for _, s := range statuses.Embedded.Elements {
		if strings.EqualFold(s.Name, strings.TrimSpace(name)) {
			return s.Links.Self.Href, nil
		}
		names = append(names, s.Name)
	}
	return "", fmt.Errorf("OpenProject has no status %q; it has %s", name, strings.Join(names, ", "))
}

// project is one of OpenProject's projects, with the parent it sits under ("" at the top).
type project struct {
	ID                            int
	Identifier, Name              string
	ParentHref, ParentTitle, Href string
}

// projects is every project, in the order OpenProject gives them.
func projects() ([]project, error) {
	var all struct {
		Embedded struct {
			Elements []struct {
				ID         int    `json:"id"`
				Identifier string `json:"identifier"`
				Name       string `json:"name"`
				Links      struct {
					Parent struct {
						Href  string `json:"href"`
						Title string `json:"title"`
					} `json:"parent"`
				} `json:"_links"`
			} `json:"elements"`
		} `json:"_embedded"`
	}
	if err := openProject("GET", "/projects?pageSize=1000", nil, &all); err != nil {
		return nil, err
	}
	var out []project
	for _, p := range all.Embedded.Elements {
		out = append(out, project{ID: p.ID, Identifier: p.Identifier, Name: p.Name, ParentHref: p.Links.Parent.Href,
			ParentTitle: p.Links.Parent.Title, Href: fmt.Sprintf("/api/v3/projects/%d", p.ID)})
	}
	return out, nil
}

// pickProject is the project with this identifier (AGT) or name (agent-tools), in any case,
// an identifier first.
func pickProject(all []project, name string) (project, error) {
	name = strings.TrimSpace(name)
	for _, p := range all {
		if strings.EqualFold(p.Identifier, name) {
			return p, nil
		}
	}
	for _, p := range all {
		if strings.EqualFold(p.Name, name) {
			return p, nil
		}
	}
	return project{}, fmt.Errorf("OpenProject has no project %q (give its identifier, such as AGT, or its name)", name)
}

// projectHref is the project with this identifier (AGT) or name (agent-tools), in any case.
func projectHref(name string) (string, error) {
	all, err := projects()
	if err != nil {
		return "", err
	}
	p, err := pickProject(all, name)
	return p.Href, err
}
