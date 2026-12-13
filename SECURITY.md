# Security policy

## Supported versions

Security fixes are made for the latest release only. Please update to the
newest version before reporting.

## Reporting a vulnerability

Please do **not** open a public issue for security problems.

Report them privately through GitHub:
**Security → Report a vulnerability** on the
[repository page](https://github.com/devmehmet/ServiceTools/security/advisories/new).

Include a description of the problem, the steps to reproduce it and the
affected version. You can expect a first answer within a week. Once a fix is
released, the advisory is published with credit to the reporter, unless you
prefer to stay anonymous.

ServiceTools handles credentials (Basic auth, tokens, WS-Security passwords)
and stores machine-local secrets in `project.local.yaml`. Problems that could
expose these are especially welcome.
