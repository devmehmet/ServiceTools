# ServiceTools User Guide

## Getting started

ServiceTools is a desktop client for calling and testing SOAP/WSDL services. Every project is a plain folder on disk that you can put in Git and share with your team.

On first launch you see the **welcome screen**:

- **New project** — asks for a project name, then where to create its folder.
- **Open project** — opens an existing project folder.
- **Import SoapUI project** — converts a SoapUI `.xml` project (services, requests, variables). A summary and any notes are shown afterwards.
- **Import exported project** — creates a new project folder from a single-file export (`.stproj.yaml`).
- **Recent projects** — reopen with one click.

While a project is open, the same actions are in the **project name ▾** menu in the top bar, together with recent projects, **Project settings**, **Export as single file**, **Export as SoapUI project**, **Reload from disk** and **Close project**.

A typical flow:

1. Add a service with **+ Add WSDL**.
2. In the tree on the left, click **Request 1** under an operation.
3. Fill in the `?` placeholders in the body and press **▶ Send** (Ctrl+Enter).
4. Keep your changes with **Save** (Ctrl+S).

## Screen layout

- **Top bar:** it is also the window's title bar (drag it to move the window, double-click to maximize). From left: **☰** main menu, project menu, **+ Add WSDL**, **Environment** selector, **Environments…**, **Log**, **?** this guide and the **gear** for settings.
- **Main menu:** click **☰** or press **Alt** on its own to show **File / View / Help** in the top bar. Keyboard shortcuts and About are under **Help**.
- **Left panel:** the tree of services, operations and requests, plus test suites.
- **Right panel:** open tabs. Every request and test suite opens in its own tab.
- **Log panel:** HTTP traffic. Toggle it with the **Log** button or Ctrl+L.

Drag the line between panels to resize them.

## WSDL and services

### Adding a WSDL

Press **+ Add WSDL** and enter a URL, or pick a file with **Browse…**. Every schema the WSDL imports or includes is downloaded and stored in the project, so the project also works offline. Each SOAP binding in the WSDL becomes a service in the tree, and each operation gets a **Request 1** with a sample body generated from the WSDL.

How samples are generated is set in **⚙ Settings**: whether to include optional elements, and whether to add comments such as `Optional` and `CHOICE`.

### Service settings

Double-click a service, or right-click it and choose **Service settings**:

- **General:** binding and the list of endpoints (one address per line; the first is the default). Per-environment endpoints are set in **Project settings → Environments**.
- **Headers:** HTTP headers sent with every request of this service. A request header with the same name wins.
- **Default auth:** used by requests set to "Inherit from service".

### Refreshing the definition

When a service changes, right-click it and choose **Update definition from source**. The WSDL is downloaded again and compared with the stored one. Changed, added and removed operations are listed, and you can view the old and new samples side by side.

- Requests you wrote yourself are **never touched**. Those that may need the changes are listed with their missing or obsolete elements.
- If you never changed **Request 1**, it is regenerated from the new definition. If you did, you choose: back up yours and write the new sample, overwrite it, or keep yours.
- New operations get a Request 1. Operations removed from the WSDL are hidden from the tree; their files stay on disk.
- If the binding was renamed, you are asked which new binding the service maps to. Requests stay where they are.

If open tabs of that service have unsaved changes, you are asked to save them first.

### Removing a service

Right-click the service → **Remove service**. The service and all its requests are deleted from the project and from disk.

## Project tree

- The **Filter…** box searches service, operation, request and test names. While filtering, all matches are shown expanded.
- **Crosshair — Select opened tab in tree:** reveals and selects the tab you are working on. If the filter hides it, the filter is cleared.
- **Expand all / Collapse all** (chevrons apart / together): opens or closes the whole tree.
- On a service's context menu, **Expand all below** opens the service and all its operations, **Collapse** closes them.
- Clicking a request opens it in a tab. Requests with unsaved changes show **●**.
- Requests with a separate body for some environments show those environment names as a badge.

Context menus:

- **Operation:** New request. The **+** button next to the operation does the same.
- **Request:** Open, Add to favorites, Clone (Ctrl+D), Rename (F2), Add to test suite…, Delete.

With a request selected in the tree, **Enter** opens it, **F2** renames it and **Delete** deletes it.

### Favorites

Add requests and test suites you use often to the favorites at the top of the tree:

- Right-click a request or suite and choose **Add to favorites**. A **⭐ Favorites** section appears at the top of the tree.
- Drag an item to change the order. **Move up / Move down** in its context menu do the same.
- Choose **Remove from favorites** to take it off the list.
- Favorites are personal to your machine and not stored in Git. They follow renames.

## Editing requests

The top of a request tab:

- **Endpoint** box: if left empty, the greyed-out address is used. Precedence: the request's address → the selected environment's endpoint → the service's first endpoint.
- **▶ Send** (Ctrl+Enter). While sending, the button turns into **Cancel**.
- **Save** (Ctrl+S). Enabled only when there are changes.
- **Copy as ▾**: copies the request as a **curl (bash)** or **PowerShell** command. These contain real credentials; be careful when sharing them.
- **Camera ▾**: makes a PNG image of the request. By default request and response are side by side; request only or response only are also available. The image is headed with the service › operation names from the WSDL (not your own request name), the URL, the time it was sent (with time zone) and the status code; the request and response contents follow. It contains the whole XML, not just what is on screen; very long bodies are cut after 600 lines. **Copy image to clipboard** lets you paste it anywhere with Ctrl+V; **Save as PNG** writes a file. Shortcut: **Ctrl+Shift+C** (side by side, to the clipboard). The sent body shows variable values and WS-Security data in clear text; be careful when sharing it.

### Sub-tabs

- **Request:** the XML body editor. Details below.
- **Headers:** HTTP headers for this request only. Each row can be switched on or off with its checkbox. Values can contain variables such as `${name}`.
- **Auth:** authentication. See **Authentication**.
- **Variables:** variables for this request only. They override environment and project variables. This tab also shows the effective values for the selected environment and where each one comes from.
- **From response:** rules that take values from the response. See **Extracting values from responses**.
- **Options:** request timeout (seconds). Empty means the default from settings.
- **Preview:** the final request as it will be sent: variables resolved, auth headers and WS-Security added. Secrets are masked; **Show secrets** reveals them. Nonce, Created and Timestamp are regenerated when sending.

### XML editor

- **Format** (Ctrl+Shift+F) re-indents the XML.
- **Regenerate** replaces the body with a fresh sample from the WSDL, after confirmation.
- `${name}` variables are highlighted. Hover over one to see its value and where it comes from. Undefined variables are marked differently.
- Ctrl+F searches and replaces; Ctrl+Z undoes. Undo history survives switching tabs.
- **Context menu:** Cut, Copy, Paste, Select all, Copy all and **Insert file as Base64**, which writes the Base64 content of a chosen file at the cursor — handy for services that take attachments.

### Request actions

- **Clone** (Ctrl+D): makes a copy of the request.
- **Rename** (F2): the name is used as a file name, so characters such as `< > : " / \ | ? *` are not allowed.
- **Delete:** deletes the request file. This cannot be undone.

## Response

After sending, the response appears on the right with HTTP status, time (ms) and size. SOAP Faults and connection errors are flagged.

Views:

- **Response:** formatted XML.
- **Raw:** the body exactly as received.
- **Headers:** response headers. Right-click to copy a value, a name, a `name: value` line or all headers.
- **Sent request:** what was actually sent (URL, headers and body).

The **Copy** button copies whatever view is shown.

Right-click an element in the response XML and choose **Assign to variable…** to add a ready-made **From response** rule for that element's path.

## Environments and variables

### Environments

Environments (e.g. DEV / TEST / PROD) switch endpoints and variables with one click. Manage them with **Environments…** in the top bar or in **Project settings → Environments**. Each environment has:

- **Endpoints:** that environment's address for each service. Empty means the service's default endpoint. Addresses can contain `${variable}`.
- **Variables:** values specific to that environment.

Select the active environment from the **Environment** list in the top bar.

### Variables

Use variables by writing `${name}` in the body, endpoint, headers and auth fields. When the same name is defined in several places, **later entries in this list override earlier ones**:

1. Project variable
2. Project local value
3. Environment variable
4. Environment local value
5. Value taken from a response (this session)
6. Request variable

Project variables are defined in **Project settings → Variables**. To see which value a variable has in the selected environment and where it comes from, look at the request's **Variables** tab.

### Local (secret) values

Put passwords and tokens under **Local values**. They are stored only on this machine, in `project.local.yaml`, which Git ignores and exports never include. Recommended: write `${password}` in the auth field and enter its value as a local value.

## Authentication

A request's **Auth** tab offers:

- **Inherit from service:** the service's default auth is used.
- **No authentication**
- **Auth profile:** a shared profile defined in the project.
- **Custom:** settings for this request only.

Supported types:

- **HTTP Basic:** username and password.
- **Bearer token**
- **WS-Security UsernameToken:** username, password, password type (text or digest) and an optional Timestamp lifetime. Added to the SOAP Header when sending.

**Auth profiles** (**Project settings → Auth profiles**) let many requests share the same credentials.

## Per-environment body

If a request must send a different body in some environments, pick the environment from the chips above the Request editor and press **Create … body**.

- The **Default** chip is the body shared by all environments.
- When the selected environment has its own body, its name appears on the **▶ Send** button.
- **Compare with default** shows both bodies side by side. **Remove … body** makes that environment use the default body again.
- A body for an environment that no longer exists is kept, and flagged, until you remove it.

## Extracting values from responses

To use a value from a response (e.g. a login token) in later requests, add a rule on the request's **From response** tab:

- **Variable:** the name of the variable to set.
- **Source** and **Path / expression:**
  - **Element:** path under `soap:Body`, namespace-agnostic. Examples: `LoginResponse/Token`, `//Token`, `Items/Item[2]/Id`, `Header/…`
  - **XPath:** XPath 1.0. Examples: `//Item[Price > 10]/Id`, `count(//Item)`
  - **Regex:** searched in the raw body; the first capture group is taken if there is one.
  - **Header:** response header name.
  - **HTTP status**
- The **Value from last response** column immediately shows what each rule would take.

Extracted values are kept for this session, per environment, and override defined values. While there are any, the top bar shows **⟳ N values from responses**. Clicking it opens the **Current values** list, where each value can be:

- **Reset:** the defined value applies again.
- **Save as local value:** written to `project.local.yaml` (not in Git).
- **Save to environment:** written to `project.yaml` (shared with the project).

Values not made permanent are lost when the app closes.

## Test suites

Test suites run several requests in order and check their results against conditions.

### Creating

- Create a suite with the **+** on the **Test suites** heading in the tree.
- Right-click a request and choose **Add to test suite…** to add it as a test case. **Add test case** in the suite editor does the same.
- Right-click a suite to rename or delete it. Deleting a suite does not affect the requests it calls.

### Test case

Each case calls one request. Its settings:

- **Name**, **Disabled**
- **Calls:** which request to run. **Open request** opens it in a tab.
- **Environment:** the case runs in the suite's environment, or can be pinned to its own (📌).
- **Request body:** by default the request's current body is sent. **Customize for this test** makes a copy just for this case. If the source request changes later, a warning appears; you can see what changed, dismiss the warning, **Write back to request**, or **Back to reference**.
- **From response:** values taken here can be used by later cases in the same run, e.g. log in first and use the token in following calls.

### Conditions

Add conditions under **The test passes when**:

- **HTTP status**, **Element** value, **SOAP Fault** present/absent, **Response time**, **Body** text, **Response header**
- Comparisons: equals, not equals, contains, does not contain, matches regex, exists, does not exist, <, ≤, >, ≥
- Combine with **AND / OR** groups, nested as needed, e.g. `A AND (B OR C)`. Each condition's **More** menu has duplicate, wrap in group and move.
- With no conditions, a test passes when the HTTP status is below 400 and there is no SOAP Fault.
- While editing, ✓/✗ marks are re-checked against the last response. In the **Last response** list, **+** next to a value adds a condition requiring it.
- Values, element paths and header names can contain `${variable}`. They resolve the same way as when the case's request is sent: environment variables, values taken from earlier cases' responses, request variables. An undefined variable stays as written and the condition fails.

### Writing conditions as text (Hurl)

With the **Visual / Text (Hurl)** switch above the conditions you can edit the same conditions as text. The syntax is the assert syntax of **Hurl**, a widely used API testing tool:

```
status == 200
xpath "//Fault" not exists
duration < 1000
xpath "GetCustomerResponse/Customer/Id" == "${customerId}"
xpath "//Email" exists
header "Content-Type" contains "xml"
body not contains "Exception"
any {
  xpath "//Code" == "00"
  xpath "//Code" == "01"
}
```

- One condition per line; lines are combined with **AND**. `any { … }` is an **OR** group, `all { … }` an **AND** group; they can be nested.
- Queries: `status`, `duration` (ms), `body`, `header "Name"`, `xpath "path"`. `xpath "//Fault" not exists` means there must be no SOAP Fault.
- Comparisons: `==`, `!=`, `<`, `<=`, `>`, `>=`, `contains`, `not contains`, `matches "regex"` (or `/regex/`), `startsWith`, `endsWith`, `exists`, `not exists`.
- Values are quoted; numbers may be bare. Text after `#` is a comment.
- `xpath` accepts the app's short, namespace-agnostic paths (`GetCustomerResponse/Customer/Id`, `//Id`, `Items/Item[2]`).
- A Hurl **[Asserts]** section can be pasted as it is: the `HTTP 200` line, `{{variable}}` and `xpath "string(//X)"` are understood. Hurl's other queries such as `jsonpath`, `regex`, `cookie` and filters such as `| count` are not supported.
- A line with an error is reported with its line number and what was expected. Changes are not applied until the errors are fixed.

To reuse conditions in other tests, **Copy conditions** puts the text on the clipboard; in the other case press **Paste**, or paste into the text mode and make small changes. Written with `${variable}` values, the same text works in different tests without changes.

### Running

- **Run suite** (Ctrl+Enter) runs all enabled cases in order. **Stop** aborts the run.
- Use **▶ Run** for a single case.
- Results show as ✓ (passed), ✗ (failed) and ⊘ (skipped) in the tree and the suite editor.

## Traffic log

**Log** (Ctrl+L) lists every request sent and every WSDL download. The number of failures is shown on the button.

- **All / Only failures** and an environment filter
- Select an entry to see outgoing and incoming headers and bodies. Bodies over 1 MB are truncated.
- **Clear** empties the list.
- With **⚙ Settings → Write HTTP traffic to a log file** on, entries are also written to daily files. Authorization headers and WS-Security passwords are masked. **Open log folder** opens the folder.

## Tabs

- Middle-click or **✕** closes a tab. With unsaved changes, **✕** shows as **●** and you are asked when closing.
- Right-click a tab: Pin tab, Close, Close others, Close all, Clone, Rename.
- Drag a tab to change the order.
- **Pinned tabs** stay at the left of the tab bar and show 📌 instead of ✕; clicking 📌 unpins. **Close others**, **Close all** and middle-click leave pinned tabs open. To close one, use **Close** from its menu or Ctrl+W.
- Ctrl+PageDown / Ctrl+PageUp moves to the next/previous tab. Ctrl+Shift+T reopens the last closed tab.
- The mouse back/forward side buttons (or Ctrl+Alt+← / →) move through the places you visited, like an IDE: the tab and the line in the request body or response you were on.
- When tabs don't fit, scroll the tab bar with the mouse wheel. **▾** on the right lists all open tabs.
- Open tabs, tab order, pins, favorites, the selected environment and which tree nodes are expanded are remembered per project.

## Settings

**⚙ Settings:**

- **Language:** Auto, English, Türkçe
- **Theme:** System, Light, Dark
- **Editor font size**
- **Request timeout:** the default; a request's **Options** tab can override it.
- **Proxy:** e.g. `http://proxy:8080`
- **Accept invalid TLS certificates:** for test environments only.
- **Sample generation:** optional elements and comments.
- **Write HTTP traffic to a log file**

## Project files and Git

A project folder contains:

- `project.yaml` — project settings, environments, variables, auth profiles
- `project.local.yaml` — machine-local secrets (**not** in Git)
- `wsdl/` — stored copies of the downloaded WSDL and schemas
- `services/<service>/service.yaml` — service settings
- `services/<service>/<operation>/<request>.xml` — request bodies
- `tests/<suite>.yaml` — test suites
- `.servicetools/` — UI state such as open tabs (not in Git)

Everything is plain text, so changes are easy to review in Git. If you changed files outside the app, use **Reload from disk**.

**Export as single file** writes the whole project to one `.stproj.yaml` file, without local secrets. The recipient opens it with **Import exported project** on the welcome screen.

### Exporting to SoapUI

**project name ▾ → Export as SoapUI project** writes a `-soapui-project.xml` file that SoapUI opens with **Import Project**.

- **Services:** the WSDL and schemas are embedded; SoapUI needs no network access.
- **Requests:** when the project has environments, each request is saved once per environment as `RequestName-ENVIRONMENT`, e.g. `GetCustomer-PROD`, with that environment's endpoint, environment-specific body and variable values. Without environments requests keep their names. Headers and authentication (Basic, Bearer, WS-Security) are exported too.
- **Variables:** project variables become SoapUI project properties and stay as `${#Project#name}` in requests. Environment variables are written into each copy with that environment's value.
- **Secrets:** values from `project.local.yaml` are **never** written; they become empty properties. The ones to fill in are listed after the export.
- **Test suites (optional):** with **Include test suites** checked, each suite becomes a TestSuite and each case a TestCase. You also choose the environment the tests run in; cases with their own environment keep it.
  - Simple conditions become SoapUI assertions: HTTP status, SOAP Fault, response time (Response SLA), Contains / Not Contains, XPath Match.
  - OR groups, header conditions and comparisons SoapUI has no assertion for are evaluated in one **Groovy Script Assertion**, the same way as in ServiceTools.
  - Rules that take values from responses become a Script Assertion too; it writes the values to project properties for later cases.

The export uses the saved files; unsaved changes are not included.

## Keyboard shortcuts

- **Ctrl+Enter** — Send request / run suite
- **Ctrl+S** — Save
- **Ctrl+D** — Clone request
- **Ctrl+W** — Close tab
- **Ctrl+Shift+T** — Reopen closed tab
- **Ctrl+PageDown / PageUp** — Next / previous tab
- **Ctrl+Alt+← / →**, mouse side buttons — Back / forward to previous place
- **Ctrl+Shift+C** — Copy request + response image
- **Ctrl+Shift+F** — Format XML
- **Ctrl+L** — Show / hide traffic log
- **F2** — Rename request
- **F1** — Open this guide

On macOS use ⌘ instead of Ctrl.
