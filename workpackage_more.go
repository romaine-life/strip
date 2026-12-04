package strip

// The rest of work-item-management (AGT-12): creating and relating work packages, finding them, projects,
// and editing a comment, so every OpenProject call a session makes goes through work-item-management.

import (
	"encoding/json"
	"errors"
	"fmt"
	"net/url"
	"sort"
	"strconv"
	"strings"
	"sync"
	"time"
)

// workPackageNumber is a work package's number, which links between work packages use.
func workPackageNumber(id string) (int, error) {
	if err := checkID(id); err != nil {
		return 0, err
	}
	var wp struct {
		ID int `json:"id"`
	}
	if err := openProject("GET", "/work_packages/"+id, nil, &wp); err != nil {
		return 0, err
	}
	return wp.ID, nil
}

// typeHref is the type with this name in the project, in any case.
func typeHref(project, name string) (string, error) {
	var types struct {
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
	if err := openProject("GET", strings.TrimPrefix(project, "/api/v3")+"/types", nil, &types); err != nil {
		return "", err
	}
	var names []string
	for _, t := range types.Embedded.Elements {
		if strings.EqualFold(t.Name, strings.TrimSpace(name)) {
			return t.Links.Self.Href, nil
		}
		names = append(names, t.Name)
	}
	return "", fmt.Errorf("that project has no type %q; it has %s", name, strings.Join(names, ", "))
}

// NewWorkPackage is what work-item-management create files; Type defaults to Task.
type NewWorkPackage struct {
	Project, Subject, Description, Type string
}

// CreateWorkPackage files a work package in a project named as people do.
func CreateWorkPackage(n NewWorkPackage) (*Ticket, error) {
	subject := strings.TrimSpace(n.Subject)
	if subject == "" || strings.ContainsAny(subject, "\r\n") {
		return nil, errors.New("--subject is missing or more than one line")
	}
	if strings.TrimSpace(n.Project) == "" {
		return nil, errors.New("--project is missing: give its identifier, such as AGT, or its name")
	}
	project, err := projectHref(n.Project)
	if err != nil {
		return nil, err
	}
	kind := n.Type
	if kind == "" {
		kind = "Task"
	}
	typ, err := typeHref(project, kind)
	if err != nil {
		return nil, err
	}
	body := map[string]any{"subject": subject, "_links": map[string]any{"type": map[string]string{"href": typ}}}
	if d := strings.TrimSpace(n.Description); d != "" {
		body["description"] = map[string]string{"format": "markdown", "raw": d}
	}
	var wp workPackage
	if err := openProject("POST", strings.TrimPrefix(project, "/api/v3")+"/work_packages", body, &wp); err != nil {
		return nil, err
	}
	return wp.ticket(), nil
}

// RelateWorkPackages links from to to; kind is OpenProject's relation type, such as
// relates, blocks, follows or duplicates. OpenProject keeps one link between two work
// packages, so a link that already exists is looked for first: the same kind is already
// true and reports already, and another kind is refused, naming it (AGT-63).
func RelateWorkPackages(from, to, kind string) (already bool, err error) {
	if kind == "" {
		kind = "relates"
	}
	a, err := workPackageNumber(from)
	if err != nil {
		return false, err
	}
	b, err := workPackageNumber(to)
	if err != nil {
		return false, err
	}
	existing, _, err := relationBetween(a, b)
	if err != nil {
		return false, err
	}
	switch existing {
	case "":
	case kind:
		return true, nil
	default:
		return false, fmt.Errorf("%s already %s %s, and OpenProject keeps one link between two work packages", from, existing, to)
	}
	var done struct{}
	return false, openProject("POST", fmt.Sprintf("/work_packages/%d/relations", a), map[string]any{
		"type":   kind,
		"_links": map[string]any{"to": map[string]string{"href": fmt.Sprintf("/api/v3/work_packages/%d", b)}},
	}, &done)
}

// UnrelateWorkPackages takes off the link between two work packages, whichever of them
// made it, and gives its kind as read from a's side; a link added by mistake otherwise
// stays for good (AGT-72). There being no link is an error, so a mistyped ID says so.
func UnrelateWorkPackages(from, to string) (kind string, err error) {
	a, err := workPackageNumber(from)
	if err != nil {
		return "", err
	}
	b, err := workPackageNumber(to)
	if err != nil {
		return "", err
	}
	kind, id, err := relationBetween(a, b)
	if err != nil {
		return "", err
	}
	if kind == "" {
		return "", fmt.Errorf("%s and %s aren't linked", from, to)
	}
	return kind, openProject("DELETE", fmt.Sprintf("/relations/%d", id), nil, nil)
}

// relationBetween is the kind of the link from work package a to b, read from a's
// side (a link b made as "follows" is "precedes" here), and the link's own ID, or ""
// when there is none.
func relationBetween(a, b int) (string, int, error) {
	var relations struct {
		Embedded struct {
			Elements []struct {
				ID          int    `json:"id"`
				Type        string `json:"type"`
				ReverseType string `json:"reverseType"`
				Links       struct {
					From, To struct {
						Href string `json:"href"`
					}
				} `json:"_links"`
			} `json:"elements"`
		} `json:"_embedded"`
	}
	if err := openProject("GET", fmt.Sprintf("/work_packages/%d/relations", a), nil, &relations); err != nil {
		return "", 0, err
	}
	self, other := fmt.Sprintf("/api/v3/work_packages/%d", a), fmt.Sprintf("/api/v3/work_packages/%d", b)
	for _, r := range relations.Embedded.Elements {
		switch {
		case r.Links.From.Href == self && r.Links.To.Href == other:
			return r.Type, r.ID, nil
		case r.Links.From.Href == other && r.Links.To.Href == self:
			return r.ReverseType, r.ID, nil
		}
	}
	return "", 0, nil
}

// Search is what work-item-management find looks for; an empty field doesn't narrow it.
type Search struct {
	Project, Status, Text string
	Open                  bool
}

// FoundWorkPackage is one line of work-item-management find.
type FoundWorkPackage struct {
	Key, Status, Project, Subject string
}

func filter(name, operator string, values ...string) map[string]any {
	if values == nil {
		values = []string{}
	}
	return map[string]any{name: map[string]any{"operator": operator, "values": values}}
}

// FindWorkPackages lists the work packages matching s, newest first, every one of them:
// it reads OpenProject a page at a time until it has them all (WIM-1).
func FindWorkPackages(s Search) ([]FoundWorkPackage, error) {
	var filters []map[string]any
	if s.Project != "" {
		href, err := projectHref(s.Project)
		if err != nil {
			return nil, err
		}
		filters = append(filters, filter("project", "=", strings.TrimPrefix(href, "/api/v3/projects/")))
	}
	switch {
	case s.Status != "":
		href, err := statusHref(s.Status)
		if err != nil {
			return nil, err
		}
		filters = append(filters, filter("status", "=", strings.TrimPrefix(href, "/api/v3/statuses/")))
	case s.Open:
		filters = append(filters, filter("status", "o"))
	default:
		filters = append(filters, filter("status", "*"))
	}
	if t := strings.TrimSpace(s.Text); t != "" {
		filters = append(filters, filter("search", "**", t))
	}
	f, _ := json.Marshal(filters)
	var out []FoundWorkPackage
	for page := 1; ; page++ {
		q := url.Values{"pageSize": {strconv.Itoa(findPage)}, "offset": {strconv.Itoa(page)}, "filters": {string(f)}, "sortBy": {`[["id","desc"]]`}}
		var found foundPage
		if err := openProject("GET", "/work_packages?"+q.Encode(), nil, &found); err != nil {
			return nil, err
		}
		for _, wp := range found.Embedded.Elements {
			out = append(out, FoundWorkPackage{Key: wp.DisplayID, Status: wp.Links.Status.Title, Project: wp.Links.Project.Title, Subject: wp.Subject})
		}
		if len(found.Embedded.Elements) < findPage || len(out) >= found.Total {
			return out, nil
		}
	}
}

// findPage is how many work packages FindWorkPackages asks OpenProject for at a time.
const findPage = 500

// foundPage is a page of FindWorkPackages' answer.
type foundPage struct {
	Total    int `json:"total"`
	Embedded struct {
		Elements []workPackage `json:"elements"`
	} `json:"_embedded"`
}

// OpenWorkPackage is an open work package as at-claude's session picker lists it under its
// project's repo (ATC-277).
type OpenWorkPackage struct {
	Key, Subject, Status string
	Project              ProjectRow
}

// openWorkPage is how many work packages OpenWork asks OpenProject for at a time.
const openWorkPage = 500

// openWork is a work package as OpenWork asks for it.
type openWork struct {
	DisplayID string        `json:"displayId"`
	Subject   string        `json:"subject"`
	Links     openWorkLinks `json:"_links"`
}

type openWorkLinks struct {
	Status struct {
		Title string `json:"title"`
	} `json:"status"`
	Project struct {
		Href string `json:"href"`
	} `json:"project"`
}

// openWorkFound is a page of OpenWork's answer.
type openWorkFound struct {
	Total    int `json:"total"`
	Embedded struct {
		Elements []openWork `json:"elements"`
	} `json:"_embedded"`
}

// OpenWork lists every open work package, the one changed last first, each with its project.
// It asks OpenProject only for the fields it gives, which answers far faster than whole work
// packages: under a second for nine hundred of them, against fifteen.
func OpenWork() ([]OpenWorkPackage, error) {
	all, err := projects()
	if err != nil {
		return nil, err
	}
	f, _ := json.Marshal([]map[string]any{filter("status", "o")})
	var out []OpenWorkPackage
	for page := 1; ; page++ {
		q := url.Values{"pageSize": {strconv.Itoa(openWorkPage)}, "offset": {strconv.Itoa(page)}, "filters": {string(f)},
			"sortBy": {`[["updatedAt","desc"]]`}, "select": {"total,elements/displayId,elements/subject,elements/status,elements/project"}}
		var found openWorkFound
		if err := openProject("GET", "/work_packages?"+q.Encode(), nil, &found); err != nil {
			return nil, err
		}
		for _, wp := range found.Embedded.Elements {
			w := OpenWorkPackage{Key: wp.DisplayID, Subject: wp.Subject, Status: wp.Links.Status.Title}
			for _, p := range all {
				if p.Href == wp.Links.Project.Href {
					w.Project = row(all, p)
				}
			}
			out = append(out, w)
		}
		if len(found.Embedded.Elements) < openWorkPage || len(out) >= found.Total {
			return out, nil
		}
	}
}

// ProjectRow is one line of work-item-management projects: Parent is the name of the
// project it sits under and ParentIdentifier that project's identifier, both "" at the top.
type ProjectRow struct {
	Identifier, Name, Parent, ParentIdentifier string
}

// row is p as a ProjectRow, its parent's identifier found in all.
func row(all []project, p project) ProjectRow {
	r := ProjectRow{Identifier: p.Identifier, Name: p.Name, Parent: p.ParentTitle}
	for _, q := range all {
		if p.ParentHref != "" && q.Href == p.ParentHref {
			r.ParentIdentifier = q.Identifier
		}
	}
	return r
}

// ListProjects lists every project with its identifier and its parent, by name.
func ListProjects() ([]ProjectRow, error) {
	all, err := projects()
	if err != nil {
		return nil, err
	}
	var out []ProjectRow
	for _, p := range all {
		out = append(out, row(all, p))
	}
	sort.SliceStable(out, func(i, j int) bool { return strings.ToLower(out[i].Name) < strings.ToLower(out[j].Name) })
	return out, nil
}

// NewProject is a project CreateProjectFrom makes: an empty Identifier lets OpenProject make
// one from the name, and an empty Parent makes it a top-level project. Parent is a
// project's identifier or name; Description is markdown.
type NewProject struct {
	Name, Identifier, Description, Parent string
}

// CreateProject makes a top-level project; identifier may be empty, for OpenProject to
// make one from the name.
func CreateProject(name, identifier, description string) (ProjectRow, error) {
	return CreateProjectFrom(NewProject{Name: name, Identifier: identifier, Description: description})
}

// CreateProjectFrom makes a project, under Parent when one is named.
func CreateProjectFrom(n NewProject) (ProjectRow, error) {
	name := strings.TrimSpace(n.Name)
	if name == "" {
		return ProjectRow{}, errors.New("the project needs a name")
	}
	body := map[string]any{"name": name}
	if identifier := strings.TrimSpace(n.Identifier); identifier != "" {
		body["identifier"] = identifier
	}
	if d := strings.TrimSpace(n.Description); d != "" {
		body["description"] = map[string]string{"format": "markdown", "raw": d}
	}
	var parent project
	if strings.TrimSpace(n.Parent) != "" {
		all, err := projects()
		if err != nil {
			return ProjectRow{}, err
		}
		if parent, err = pickProject(all, n.Parent); err != nil {
			return ProjectRow{}, err
		}
		body["_links"] = map[string]any{"parent": map[string]string{"href": parent.Href}}
	}
	var made struct {
		Identifier string `json:"identifier"`
		Name       string `json:"name"`
	}
	if err := openProject("POST", "/projects", body, &made); err != nil {
		return ProjectRow{}, err
	}
	return ProjectRow{Identifier: made.Identifier, Name: made.Name, Parent: parent.Name, ParentIdentifier: parent.Identifier}, nil
}

// ProjectChange is what SetProject changes, an empty field left alone: Parent moves the
// project under another (its identifier or name), TopLevel moves it out from under its
// parent, and Description replaces its description (markdown).
type ProjectChange struct {
	Parent, Description string
	TopLevel            bool
}

// SetProject moves a project under another or to the top, and changes its description.
// A session's strip finds its repo's project among the top-level ones by name (projectFor),
// so a move to the top is refused when another top-level project has the name.
func SetProject(name string, c ProjectChange) (ProjectRow, error) {
	parentName, description := strings.TrimSpace(c.Parent), strings.TrimSpace(c.Description)
	if parentName != "" && c.TopLevel {
		return ProjectRow{}, errors.New("give a parent or top level, not both")
	}
	if parentName == "" && !c.TopLevel && description == "" {
		return ProjectRow{}, errors.New("nothing to change: give a parent, top level or a description")
	}
	all, err := projects()
	if err != nil {
		return ProjectRow{}, err
	}
	p, err := pickProject(all, name)
	if err != nil {
		return ProjectRow{}, err
	}
	body := map[string]any{}
	switch {
	case parentName != "":
		parent, err := pickProject(all, parentName)
		if err != nil {
			return ProjectRow{}, err
		}
		body["_links"] = map[string]any{"parent": map[string]string{"href": parent.Href}}
		p.ParentHref, p.ParentTitle = parent.Href, parent.Name
	case c.TopLevel:
		for _, q := range all {
			if q.ID != p.ID && q.ParentHref == "" && strings.EqualFold(q.Name, p.Name) {
				return ProjectRow{}, fmt.Errorf("project %s, at the top level, is already named %q", q.Identifier, q.Name)
			}
		}
		body["_links"] = map[string]any{"parent": map[string]any{"href": nil}}
		p.ParentHref, p.ParentTitle = "", ""
	}
	if description != "" {
		body["description"] = map[string]string{"format": "markdown", "raw": description}
	}
	var changed struct {
		Identifier string `json:"identifier"`
		Name       string `json:"name"`
	}
	if err := openProject("PATCH", strings.TrimPrefix(p.Href, "/api/v3"), body, &changed); err != nil {
		return ProjectRow{}, err
	}
	p.Identifier, p.Name = changed.Identifier, changed.Name
	return row(all, p), nil
}

// RenameProject gives a project a new name. A session's strip finds its repo's project by
// name (projectFor), so a renamed repo's project is renamed with it (OPADMIN-35); a name
// another top-level project already has is refused, since the strip would take whichever
// came first.
func RenameProject(project, name string) (ProjectRow, error) {
	if name = strings.TrimSpace(name); name == "" || strings.ContainsAny(name, "\r\n") {
		return ProjectRow{}, errors.New("the new name is missing or more than one line")
	}
	href, err := projectHref(project)
	if err != nil {
		return ProjectRow{}, err
	}
	var all struct {
		Embedded struct {
			Elements []struct {
				ID         int    `json:"id"`
				Identifier string `json:"identifier"`
				Name       string `json:"name"`
				Links      struct {
					Parent struct {
						Href string `json:"href"`
					} `json:"parent"`
				} `json:"_links"`
			} `json:"elements"`
		} `json:"_embedded"`
	}
	if err := openProject("GET", "/projects?pageSize=1000", nil, &all); err != nil {
		return ProjectRow{}, err
	}
	for _, p := range all.Embedded.Elements {
		if fmt.Sprintf("/api/v3/projects/%d", p.ID) != href && p.Links.Parent.Href == "" && strings.EqualFold(p.Name, name) {
			return ProjectRow{}, fmt.Errorf("project %s is already named %q", p.Identifier, p.Name)
		}
	}
	var renamed struct {
		Identifier string `json:"identifier"`
		Name       string `json:"name"`
	}
	if err := openProject("PATCH", strings.TrimPrefix(href, "/api/v3"), map[string]any{"name": name}, &renamed); err != nil {
		return ProjectRow{}, err
	}
	return ProjectRow{Identifier: renamed.Identifier, Name: renamed.Name}, nil
}

// EditComment replaces a comment's text, by the number work-item-management show --comments gives it.
// OpenProject takes the new text as a plain string here.
func EditComment(activity int, text string) error {
	if activity <= 0 {
		return errors.New("give the comment's number, from work-item-management show <ID> --comments")
	}
	if text = strings.TrimSpace(text); text == "" {
		return errors.New("the comment is empty")
	}
	var done struct{}
	return openProject("PATCH", fmt.Sprintf("/activities/%d", activity), map[string]any{"comment": text}, &done)
}

// ProjectView is one project in full, as work-item-management project shows it: Parent
// and ParentIdentifier are "" at the top, and Description is its markdown as written.
type ProjectView struct {
	Identifier, Name, Parent, ParentIdentifier, Description string
}

// ShowProject reads a project, by identifier or name, with its parent and description. A
// session opened for a journal reads what the journal covers from it (SES-453).
func ShowProject(name string) (ProjectView, error) {
	all, err := projects()
	if err != nil {
		return ProjectView{}, err
	}
	p, err := pickProject(all, name)
	if err != nil {
		return ProjectView{}, err
	}
	var got struct {
		Identifier  string `json:"identifier"`
		Name        string `json:"name"`
		Description struct {
			Raw string `json:"raw"`
		} `json:"description"`
		Links struct {
			Parent struct {
				Href  string `json:"href"`
				Title string `json:"title"`
			} `json:"parent"`
		} `json:"_links"`
	}
	if err := openProject("GET", strings.TrimPrefix(p.Href, "/api/v3"), nil, &got); err != nil {
		return ProjectView{}, err
	}
	r := row(all, project{Identifier: got.Identifier, Name: got.Name, ParentHref: got.Links.Parent.Href, ParentTitle: got.Links.Parent.Title})
	return ProjectView{Identifier: r.Identifier, Name: r.Name, Parent: r.Parent, ParentIdentifier: r.ParentIdentifier, Description: got.Description.Raw}, nil
}

// changedPage is how many whole work packages OpenWorkChanged asks OpenProject for at a time:
// each takes it about seventeen milliseconds, so a page answers in under two seconds.
const changedPage = 100

// changedAtOnce is how many of OpenWorkChanged's pages are asked for at the same time.
const changedAtOnce = 10

// changedFound is a page of OpenWorkChanged's answer.
type changedFound struct {
	Total    int `json:"total"`
	Embedded struct {
		Elements []struct {
			DisplayID string    `json:"displayId"`
			UpdatedAt time.Time `json:"updatedAt"`
		} `json:"elements"`
	} `json:"_embedded"`
}

// OpenWorkChanged is when each open work package changed at or after since last changed, by
// its ID; every open one's when since is zero (ATC-288). OpenProject gives a work package's
// updatedAt only with the whole work package, never in OpenWork's select, so a caller keeps
// the answer and asks only for what changed since it last asked. The pages are in the order
// the work packages were created, so one changing while they are read moves no other between
// pages.
func OpenWorkChanged(since time.Time) (map[string]time.Time, error) {
	filters := []map[string]any{filter("status", "o")}
	if !since.IsZero() {
		filters = append(filters, filter("updatedAt", "<>d", since.UTC().Format(time.RFC3339), ""))
	}
	f, _ := json.Marshal(filters)
	get := func(page int) (changedFound, error) {
		q := url.Values{"pageSize": {strconv.Itoa(changedPage)}, "offset": {strconv.Itoa(page)}, "filters": {string(f)},
			"sortBy": {`[["id","asc"]]`}}
		var found changedFound
		err := openProject("GET", "/work_packages?"+q.Encode(), nil, &found)
		return found, err
	}
	first, err := get(1)
	if err != nil {
		return nil, err
	}
	pages := []changedFound{first}
	if n := (first.Total + changedPage - 1) / changedPage; n > 1 {
		pages = append(pages, make([]changedFound, n-1)...)
		errs := make([]error, n)
		var wg sync.WaitGroup
		turn := make(chan struct{}, changedAtOnce)
		for i := 1; i < n; i++ {
			wg.Add(1)
			go func() {
				defer wg.Done()
				turn <- struct{}{}
				defer func() { <-turn }()
				pages[i], errs[i] = get(i + 1)
			}()
		}
		wg.Wait()
		if err := errors.Join(errs...); err != nil {
			return nil, err
		}
	}
	out := map[string]time.Time{}
	for _, p := range pages {
		for _, wp := range p.Embedded.Elements {
			out[wp.DisplayID] = wp.UpdatedAt
		}
	}
	return out, nil
}
