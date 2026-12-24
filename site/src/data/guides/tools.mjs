export default [
  {
    slug: 'thunderbird',
    name: 'Thunderbird',
    short: 'Add an Outgoing Server (SMTP) entry in Thunderbird that sends to smtp4dev.',
    metaTitle: 'Test Thunderbird SMTP with smtp4dev',
    metaDescription: 'Add a Thunderbird Outgoing Server (SMTP) for smtp4dev at localhost port 2525 with Connection security None and no authentication, then send a test message.',
    intro: 'Thunderbird sends mail through the SMTP server selected in Account Settings, separate from the incoming server. Add an Outgoing Server entry for smtp4dev, assign it to an identity, and send a message to see it captured instantly.',
    snippet: {
      language: 'text',
      label: 'Outgoing Server (SMTP) entry',
      code: 'Description: smtp4dev\nServer Name: localhost\nPort: 2525\nConnection security: None\nAuthentication method: No Authentication\nUser Name: (leave empty)',
    },
    steps: [
      {
        title: 'Open Outgoing Server settings',
        text: 'Open **Edit → Account Settings** (application menu → Account Settings on macOS/Linux) and select **Outgoing Server (SMTP)** at the bottom of the left pane.',
      },
      {
        title: 'Add the smtp4dev server',
        text: 'Click **Add...** and set Description `smtp4dev`, Server Name `localhost`, Port `2525`, Connection security `None`, Authentication method `No Authentication` (or `Normal password` with any user name/password, which smtp4dev accepts by default). Click OK.',
      },
      {
        title: 'Assign it to your account',
        text: "Select your email account and choose `smtp4dev` in the **Outgoing Server (SMTP)** dropdown. Optionally point the account's incoming server at smtp4dev's IMAP listener on port `143` to read captured mail.",
      },
      {
        title: 'Send and verify',
        text: 'Compose a new message and click **Send**, then check `http://localhost:5000` or `curl http://localhost:5000/api/messages`.',
      },
    ],
    officialDocs: [
      { label: 'Mozilla Support: Manual Account Configuration', url: 'https://support.mozilla.org/en-US/kb/manual-account-configuration' },
      { label: 'Mozilla Support: Configuration Options for Sending Messages', url: 'https://support.mozilla.org/en-US/kb/configuration-options-sending-messages' },
    ],
    notes: [
      'Thunderbird prompts for a password if you choose `Normal password`; any value works with default smtp4dev settings.',
      'If smtp4dev runs on another machine, replace `localhost` with its hostname or IP address.',
      'The Outgoing Server (SMTP) list is shared by all accounts and identities in Thunderbird.',
    ],
  },
  {
    slug: 'swaks',
    name: 'swaks',
    short: 'Use swaks to send a test email to smtp4dev and inspect the full SMTP transaction.',
    metaTitle: 'Send test emails with swaks and smtp4dev',
    metaDescription: 'Use swaks to send a test email to smtp4dev on localhost port 2525, watch the full SMTP transaction, and confirm the message arrives in the web UI or API.',
    intro: 'swaks is a scriptable SMTP transaction tester that prints every command and response. Use it to send a message straight to smtp4dev, exercise AUTH or TLS options, and verify the server side.',
    snippet: {
      language: 'bash',
      label: 'Send a test message',
      code: 'swaks --to you@example.com \\\n  --from sender@example.com \\\n  --server localhost:2525 \\\n  --header "Subject: Test from swaks" \\\n  --body "Hello from swaks"',
    },
    steps: [
      {
        title: 'Install swaks',
        text: 'Install swaks with your package manager, for example `brew install swaks` or `apt install swaks` (it is a Perl script).',
      },
      {
        title: 'Run swaks against smtp4dev',
        text: 'Run the command above. `--server localhost:2525` selects smtp4dev, and swaks prints the banner, EHLO, MAIL FROM, RCPT TO and DATA dialogue.',
      },
      {
        title: 'Optionally exercise AUTH or TLS',
        text: 'Add `--auth LOGIN --auth-user user --auth-password pass` to test authentication (smtp4dev accepts any credentials by default). Add `-tls` only if you have enabled STARTTLS in smtp4dev, or `-tlsc` for implicit TLS.',
      },
      {
        title: 'Verify in smtp4dev',
        text: 'Open `http://localhost:5000` or run `curl http://localhost:5000/api/messages`; the message should be listed with subject `Test from swaks`.',
      },
    ],
    officialDocs: [
      { label: 'swaks home page', url: 'https://jetmore.org/john/code/swaks/' },
      { label: 'swaks reference documentation', url: 'https://jetmore.org/john/code/swaks/latest/doc/ref.txt' },
    ],
    notes: [
      'Without `--server`, swaks looks up the recipient domain\'s MX records and uses port 25, so always pass `--server localhost:2525` for a 2525 smtp4dev.',
      'swaks does not attempt STARTTLS unless you pass `-tls` (or `-tlso` for optional STARTTLS).',
      '`--quit-after RCPT` (or `HELO`) stops the transaction early, which is useful for probing server responses without sending a message.',
    ],
  },
  {
    slug: 'curl',
    name: 'curl',
    short: "Send a raw RFC 5322 email to smtp4dev directly with curl's SMTP support.",
    metaTitle: 'Send test emails with curl and smtp4dev',
    metaDescription: 'Send an RFC 5322 email to smtp4dev using curl with smtp://localhost:2525, --mail-from, --mail-rcpt and --upload-file, then verify the capture.',
    intro: "curl speaks SMTP directly, making it a dependency-free way to send a raw RFC 5322 message to smtp4dev from any CI step or shell. Point `smtp://` at smtp4dev's port, supply envelope sender and recipient, and upload the message file.",
    snippet: {
      language: 'bash',
      label: 'Send a raw RFC 5322 email',
      code: "cat > email.txt <<'EOF'\nFrom: sender@example.com\nTo: you@example.com\nSubject: Test from curl\n\nHello from curl\nEOF\ncurl --url \"smtp://localhost:2525\" \\\n  --mail-from \"sender@example.com\" \\\n  --mail-rcpt \"you@example.com\" \\\n  --upload-file email.txt",
    },
    steps: [
      {
        title: 'Create the message file',
        text: 'Write `email.txt` with RFC 5322 headers (`From:`, `To:`, `Subject:`), a blank line, then the body. curl adds no headers of its own.',
      },
      {
        title: 'Upload it with curl',
        text: 'Run curl with `--url smtp://localhost:2525`, `--mail-from "sender@example.com"`, `--mail-rcpt "you@example.com"` and `--upload-file email.txt`. Repeat `--mail-rcpt` for each additional recipient.',
      },
      {
        title: 'Optional: test authentication',
        text: 'Add `--user "user:pass"` to make curl attempt SMTP AUTH; smtp4dev accepts any credentials by default. Do not add `--ssl` or `--ssl-reqd` unless TLS is enabled in smtp4dev.',
      },
      {
        title: 'Verify in smtp4dev',
        text: 'Open `http://localhost:5000` or run `curl http://localhost:5000/api/messages` to confirm the message was captured.',
      },
    ],
    officialDocs: [
      { label: 'everything curl: SMTP', url: 'https://everything.curl.dev/usingcurl/smtp.html' },
      { label: 'curl man page (--mail-from, --mail-rcpt)', url: 'https://curl.se/docs/manpage.html#--mail-from' },
    ],
    notes: [
      "Use `smtp://`, not `smtps://`: the latter selects implicit TLS (default port 465) and fails against smtp4dev's default TLS-off listener.",
      'Because curl does not add `Date`, `Message-ID` or MIME headers, include them in the file if your assertions or email client need them.',
      'Port 2525 assumes smtp4dev was started with `--smtpport=2525` or `-p 2525:25`; otherwise use `smtp://localhost:25`.',
    ],
  },
  {
    slug: 'postfix',
    name: 'Postfix',
    short: 'Relay mail from Postfix to smtp4dev so apps that can only use localhost:25 still get captured.',
    metaTitle: 'Relay Postfix mail to smtp4dev on port 2525',
    metaDescription: 'Set Postfix relayhost = [localhost]:2525 in main.cf so apps that only send to localhost port 25 land in smtp4dev, then send and verify with the API.',
    intro: "Some apps can only hand mail to a local MTA on port 25 and cannot set an SMTP port. Run Postfix as a local relay that forwards everything to smtp4dev on 2525, and those apps' messages appear in smtp4dev unchanged.",
    snippet: {
      language: 'text',
      label: '/etc/postfix/main.cf',
      code: '# /etc/postfix/main.cf\nrelayhost = [localhost]:2525\ninet_interfaces = loopback-only\nmydestination =',
    },
    steps: [
      {
        title: 'Free port 25 for Postfix',
        text: 'Install Postfix on the same host as smtp4dev, with smtp4dev listening on 2525 (for example `smtp4dev --smtpport=2525` or `docker run -p 5000:80 -p 2525:25 rnwood/smtp4dev:v3`) so Postfix can own port 25.',
      },
      {
        title: 'Edit main.cf',
        text: 'Add the three lines above to `/etc/postfix/main.cf`. The square brackets in `[localhost]:2525` suppress MX lookups, and `mydestination =` makes Postfix relay even locally addressed mail.',
      },
      {
        title: 'Reload and confirm',
        text: 'Run `sudo postfix reload` and verify with `postconf relayhost`, which should print `relayhost = [localhost]:2525`.',
      },
      {
        title: "Send through the local MTA and verify",
        text: "Send from the legacy app or run `printf 'From: sender@example.com\\nTo: you@example.com\\nSubject: via Postfix\\n\\nHello\\n' | sendmail you@example.com`, check `postqueue -p` is empty, then confirm in `http://localhost:5000` or via `curl http://localhost:5000/api/messages`.",
      },
    ],
    officialDocs: [
      { label: 'Postfix postconf(5): relayhost', url: 'https://www.postfix.org/postconf.5.html#relayhost' },
      { label: 'Postfix Standard Configuration Examples', url: 'https://www.postfix.org/STANDARD_CONFIGURATION_README.html' },
    ],
    notes: [
      'Postfix and smtp4dev cannot both bind port 25 on the same host, so run smtp4dev on 2525 and update `relayhost` to match.',
      'If smtp4dev runs in Docker on the same host, `[localhost]:2525` still works because Postfix talks to the published host port.',
      '`inet_interfaces = loopback-only` keeps Postfix from accepting mail from other machines; remove `mydestination =` if local system mail should stay local instead of being relayed to smtp4dev.',
    ],
  },
  {
    slug: 'docker-compose',
    name: 'Docker Compose',
    short: 'Run smtp4dev as a Compose service, point your app at it by service name, and verify through its API.',
    metaTitle: 'Run smtp4dev with Docker Compose for app tests',
    metaDescription: 'Run smtp4dev with Docker Compose: apps send to smtp4dev:25, host tools use localhost:2525, and tests verify mail via the smtp4dev REST API.',
    intro: "Docker Compose gives smtp4dev and your app a shared network, so the app sends to the service name `smtp4dev` on port 25 without TLS or auth. Publish smtp4dev's web and SMTP ports to localhost for your browser, host-run tools, and API checks.",
    snippet: {
      language: 'yaml',
      label: 'compose.yaml',
      code: 'services:\n  smtp4dev:\n    image: rnwood/smtp4dev:v3\n    ports:\n      - "127.0.0.1:5000:80"\n      - "127.0.0.1:2525:25"\n  app:\n    build: .\n    depends_on:\n      - smtp4dev\n    environment:\n      SMTP_HOST: smtp4dev\n      SMTP_PORT: "25"\n      SMTP_SECURE: "false"',
    },
    steps: [
      {
        title: 'Start the stack',
        text: "Save the file as `compose.yaml` next to your app's Dockerfile and run `docker compose up -d`.",
      },
      {
        title: 'Use the right hostnames',
        text: 'Inside the Compose network the app sends to host `smtp4dev`, port `25`, no encryption, no auth. Processes on the host (curl, swaks, tests) use `localhost:2525`. Containers on other Docker networks must use `host.docker.internal` (or the smtp4dev container\'s IP), never `localhost`.',
      },
      {
        title: 'Verify via the REST API',
        text: 'From the host run `curl "http://localhost:5000/api/Messages?pageSize=50"`, or open `http://localhost:5000` for the web UI. The response is a JSON object whose `results` array holds message summaries; Swagger/OpenAPI docs are served at `http://localhost:5000/api`.',
      },
      {
        title: 'Reset between test runs',
        text: 'Clear captured mail with `curl -X DELETE http://localhost:5000/api/Messages/*`. Restarting the container preserves its database; for a full reset remove the service/container and any mounted data volume (`docker compose down -v`) before starting again.',
      },
    ],
    officialDocs: [
      { label: 'smtp4dev Installation (Docker)', url: 'https://github.com/smtp4dev/smtp4dev.github.io/blob/master/docs/Installation.md' },
      { label: 'smtp4dev example docker-compose.yml', url: 'https://github.com/smtp4dev/smtp4dev.github.io/blob/master/docker-compose.yml' },
      { label: 'smtp4dev Docker security guidelines', url: 'https://github.com/smtp4dev/smtp4dev.github.io/blob/master/docs/Docker-Security.md' },
    ],
    notes: [
      'The smtp4dev container listens for the web UI on port 80 and SMTP on port 25, so map `5000:80` and `2525:25` (not `5000:5000`).',
      "Binding the published ports to `127.0.0.1` on the host keeps the fake SMTP server and its API off your LAN, as smtp4dev's Docker security guide recommends.",
      'If a container outside this Compose project needs to send mail, either attach it to the same network or use `host.docker.internal` (add `extra_hosts: ["host.docker.internal:host-gateway"]` on Linux).',
    ],
  },
  {
    slug: 'github-actions',
    name: 'GitHub Actions',
    short: 'Run smtp4dev as a GitHub Actions service container and assert captured mail from a workflow step.',
    metaTitle: 'Test emails in GitHub Actions with smtp4dev',
    metaDescription: 'Run smtp4dev as a GitHub Actions service container, send mail from your job to localhost:2525, and assert it with curl against localhost:5000/api/Messages.',
    intro: 'GitHub Actions service containers give each job a fresh smtp4dev instance that steps running on the runner reach at `localhost`. Map the web and SMTP ports in `services:`, send mail from your tests, then assert on the REST API in a follow-up step.',
    snippet: {
      language: 'yaml',
      label: '.github/workflows/ci.yml',
      code: 'jobs:\n  test:\n    runs-on: ubuntu-latest\n    services:\n      smtp4dev:\n        image: rnwood/smtp4dev:v3\n        ports:\n          - 5000:80\n          - 2525:25\n    steps:\n      - uses: actions/checkout@v5\n      - run: npm ci && npm test   # tests send SMTP to localhost:2525\n      - name: Verify email via smtp4dev API\n        run: curl -fsS "http://localhost:5000/api/Messages?pageSize=50"',
    },
    steps: [
      {
        title: 'Add the service container',
        text: 'Add the `services:` block above to a job on a Linux runner (`ubuntu-latest`); service containers are Linux-only. `5000:80` and `2525:25` publish the API/UI and SMTP ports on the runner\'s localhost.',
      },
      {
        title: 'Point tests at smtp4dev',
        text: 'Configure the app under test to use SMTP host `localhost`, port `2525`, no TLS and no auth, for example through environment variables on the test step.',
      },
      {
        title: 'Assert through the API',
        text: 'Call `http://localhost:5000/api/Messages?pageSize=50` from a step or from your test framework. It returns an object whose `results` array contains message summaries (`subject`, `from`, `to`, `receivedDate` and more), and interactive Swagger/OpenAPI docs are at `http://localhost:5000/api`.',
      },
      {
        title: 'Job in a container? Use service DNS',
        text: 'If the job uses `container:`, remove the `ports:` mapping and reach smtp4dev as `smtp4dev:25` for SMTP and `http://smtp4dev/api/Messages?pageSize=50` for the API.',
      },
    ],
    officialDocs: [
      { label: 'GitHub Docs: Communicating with Docker service containers', url: 'https://docs.github.com/en/actions/tutorials/use-containerized-services/use-docker-service-containers' },
      { label: 'GitHub Actions workflow syntax: jobs.<job_id>.services', url: 'https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax#jobsjob_idservices' },
    ],
    notes: [
      'Inside a job container, `localhost` refers to that container, not the service container; use the service label (`smtp4dev`) and container ports 25 and 80.',
      'Service containers start before steps but may need a moment before accepting connections, so retry the first send or API check briefly.',
      'smtp4dev is unauthenticated by default, which is fine for ephemeral CI jobs but should never be exposed on a public host.',
      'Call `DELETE /api/Messages/*` from your tests to reset captured mail between test cases.',
    ],
  },
  {
    slug: 'playwright',
    name: 'Playwright',
    short: "Verify app-sent email in Playwright tests by polling smtp4dev's REST API with the request fixture.",
    metaTitle: 'Test email flows with Playwright and smtp4dev',
    metaDescription: 'Write a Playwright test that submits a form, polls localhost:5000/api/Messages?pageSize=50 with the request fixture, and asserts the email subject arrived.',
    intro: "Playwright can drive the signup or checkout flow that sends an email, then verify delivery without a real mailbox by polling smtp4dev's REST API with the built-in `request` fixture. `expect.poll` retries the API call until the message lands or the timeout expires.",
    snippet: {
      language: 'typescript',
      label: 'tests/email.spec.ts',
      code: "import { test, expect } from '@playwright/test';\n\ntest('signup sends welcome email', async ({ page, request }) => {\n  await request.delete('http://localhost:5000/api/Messages/*');\n  await page.goto('/signup');\n  // ...fill in the form and submit...\n  await expect.poll(async () => {\n    const res = await request.get('http://localhost:5000/api/Messages?pageSize=50');\n    const { results }: { results: { subject: string }[] } = await res.json();\n    return results.map((m) => m.subject);\n  }, { timeout: 10_000 }).toContain('Welcome aboard');\n});",
    },
    steps: [
      {
        title: 'Run smtp4dev and configure the app',
        text: 'Start smtp4dev (for example `docker run --rm -p 5000:80 -p 2525:25 rnwood/smtp4dev:v3`) and configure the app under test to send SMTP to `localhost` port `2525` with no TLS or auth.',
      },
      {
        title: 'Clear stale messages',
        text: "At the start of the test call `request.delete('http://localhost:5000/api/Messages/*')` so assertions only see mail from the current run.",
      },
      {
        title: 'Trigger the email and poll',
        text: "Drive the UI (or app API) to send the email, then use `expect.poll` to GET `http://localhost:5000/api/Messages?pageSize=50`, read the `results` array, and check the expected `subject` appears. Use `GET /api/Messages/{id}/raw` for the raw MIME content.",
      },
      {
        title: 'Run and inspect',
        text: 'Run `npx playwright test`. During local debugging open `http://localhost:5000` to view the rendered email, and `http://localhost:5000/api` for the API schema.',
      },
    ],
    officialDocs: [
      { label: 'Playwright docs: API testing', url: 'https://playwright.dev/docs/api-testing' },
      { label: 'Playwright docs: Assertions (expect.poll)', url: 'https://playwright.dev/docs/test-assertions' },
    ],
    notes: [
      'The `request` fixture sends HTTP from Node, so there are no browser CORS or mixed-content issues when calling the API on a different port.',
      "Message summaries appear in the `results` array and include `subject`, `from`, `to` and `receivedDate`; confirm the full schema for your version at `http://localhost:5000/api`.",
      'If Playwright itself runs in Docker, use `host.docker.internal` instead of `localhost` for both the app\'s SMTP host and the API base URL.',
      'Use unique subjects or clear messages per test when running tests in parallel.',
    ],
  },
  {
    slug: 'cypress',
    name: 'Cypress',
    short: "Assert app-sent email in Cypress by polling smtp4dev with cy.request and a small retry helper.",
    metaTitle: 'Test email flows with Cypress and smtp4dev',
    metaDescription: 'Use Cypress cy.request to poll smtp4dev at localhost:5000/api/Messages after a UI action, then assert the captured email subject arrived without a real inbox.',
    intro: "Cypress's `cy.request()` runs in Node, so it can call smtp4dev's REST API on port 5000 without CORS restrictions. Trigger the email from the UI or app API, poll `/api/Messages?pageSize=50` with a small recursive helper, and assert on a message in the `results` array.",
    snippet: {
      language: 'javascript',
      label: 'cypress/e2e/email.cy.js',
      code: "function waitForEmail(subject, attempts = 20) {\n  cy.request('GET', 'http://localhost:5000/api/Messages?pageSize=50').then(({ body }) => {\n    if (!body.results.some((m) => m.subject === subject)) {\n      if (attempts === 0) throw new Error(`Email \"${subject}\" not received`);\n      cy.wait(500);\n      waitForEmail(subject, attempts - 1);\n    }\n  });\n}\n\nit('sends a welcome email', () => {\n  cy.request('DELETE', 'http://localhost:5000/api/Messages/*');\n  cy.visit('/signup');\n  // ...fill in the form and submit...\n  waitForEmail('Welcome aboard');\n});",
    },
    steps: [
      {
        title: 'Run smtp4dev and configure the app',
        text: 'Start smtp4dev (for example `docker run --rm -p 5000:80 -p 2525:25 rnwood/smtp4dev:v3`) and point the app under test at SMTP `localhost` port `2525` with no TLS or auth.',
      },
      {
        title: 'Clear messages before each test',
        text: "Call `cy.request('DELETE', 'http://localhost:5000/api/Messages/*')` at the start of the test so assertions only see mail from that test.",
      },
      {
        title: 'Trigger and poll with a retry helper',
        text: 'Trigger the email via the UI or `cy.request`, then poll `GET http://localhost:5000/api/Messages?pageSize=50` and check `body.results` with the recursive helper shown (the pattern Cypress documents for polling async endpoints).',
      },
      {
        title: 'Run and verify',
        text: 'Run `npx cypress open` or `npx cypress run`. Inspect `http://localhost:5000` for the rendered message, or assert on response body fields such as `subject`, `from` and `to`.',
      },
    ],
    officialDocs: [
      { label: 'Cypress docs: cy.request()', url: 'https://docs.cypress.io/api/commands/request' },
      { label: 'Cypress docs: API testing guide', url: 'https://docs.cypress.io/app/guides/api-testing' },
    ],
    notes: [
      '`cy.request()` is not retried by chained assertions, so use the recursive polling helper instead of asserting directly on the first response.',
      '`cy.request()` runs from the Cypress Node process, so CORS does not apply and self-signed TLS certificates are not verified.',
      'If Cypress runs inside Docker, replace `localhost` with `host.docker.internal` in both the app SMTP config and the API URLs.',
      "smtp4dev's interactive API docs live at `http://localhost:5000/api`; use them to confirm JSON field names for your version.",
    ],
  },
  {
    slug: 'pytest',
    name: 'pytest',
    short: 'Start smtp4dev from a pytest fixture and assert app-sent email through the REST API.',
    metaTitle: 'Test emails in pytest with smtp4dev',
    metaDescription: 'Start smtp4dev from a pytest fixture with Testcontainers or a subprocess, send test mail to localhost, and assert it via the smtp4dev REST API.',
    intro: 'A pytest fixture can run smtp4dev once for the whole suite, hand tests its mapped API URL and SMTP port, and stop it at teardown. Tests send mail with `smtplib`, poll `/api/Messages?pageSize=50` with `requests`, and assert on the matching message in `results`.',
    snippet: {
      language: 'python',
      label: 'test_email.py',
      code: "import smtplib, time, requests, pytest\nfrom email.message import EmailMessage\n\n@pytest.fixture(scope=\"session\")\ndef smtp4dev():\n    from testcontainers.generic import GenericContainer\n    container = GenericContainer(\"rnwood/smtp4dev:v3\").with_exposed_ports(80, 25)\n    container.start()\n    api = f\"http://localhost:{container.get_exposed_port(80)}\"\n    for _ in range(50):\n        try:\n            if requests.get(f\"{api}/api/Messages?pageSize=50\", timeout=1).ok:\n                break\n        except requests.RequestException:\n            time.sleep(0.2)\n    yield api, container.get_exposed_port(25)\n    container.stop()\n\ndef test_welcome_email(smtp4dev):\n    api, smtp_port = smtp4dev\n    requests.delete(f\"{api}/api/Messages/*\", timeout=5).raise_for_status()\n    message = EmailMessage()\n    message[\"From\"], message[\"To\"], message[\"Subject\"] = \"app@example.com\", \"user@example.com\", \"Welcome\"\n    message.set_content(\"Hello from pytest\")\n    with smtplib.SMTP(\"localhost\", smtp_port) as smtp:\n        smtp.send_message(message)\n    for _ in range(20):\n        results = requests.get(f\"{api}/api/Messages?pageSize=50\", timeout=5).json()[\"results\"]\n        captured = next((item for item in results if item[\"subject\"] == \"Welcome\"), None)\n        if captured:\n            break\n        time.sleep(0.5)\n    else:\n        pytest.fail(\"Welcome email not received\")\n    raw = requests.get(f\"{api}/api/Messages/{captured['id']}/raw\", timeout=5).text\n    assert \"Hello from pytest\" in raw",
    },
    steps: [
      {
        title: 'Install dependencies',
        text: 'Run `pip install pytest requests testcontainers` and make sure a Docker daemon is available.',
      },
      {
        title: 'Start smtp4dev in a fixture',
        text: 'Use the session-scoped fixture shown, which starts `rnwood/smtp4dev:v3` and publishes container ports 80 and 25 on random host ports. Alternatively spawn the binary with `subprocess.Popen(["smtp4dev", "--smtpport=2525", "--urls=http://localhost:5000"])` and wait until `GET /api/Messages?pageSize=50` returns 200.',
      },
      {
        title: 'Send and poll',
        text: "In each test clear state with `requests.delete(f\"{api}/api/Messages/*\")`, send with `smtplib.SMTP(\"localhost\", smtp_port)` (no STARTTLS or login), then poll `GET /api/Messages?pageSize=50` and read the `results` array until the expected `subject` appears.",
      },
      {
        title: 'CI alternatives',
        text: "For raw-message capture in CI, launch smtp4dev with `--delivertostdout=\"*\" --exitafter=N` and parse stdout, or fetch `GET /api/Messages/{id}/raw` from the fixture's API for the full MIME source.",
      },
    ],
    officialDocs: [
      { label: 'pytest docs: Fixtures', url: 'https://docs.pytest.org/en/stable/how-to/fixtures.html' },
      { label: 'Testcontainers for Python docs', url: 'https://testcontainers-python.readthedocs.io/en/latest/' },
      { label: 'smtp4dev docs: Using smtp4dev in Automated Tests', url: 'https://github.com/smtp4dev/smtp4dev.github.io/blob/master/docs/Testing.md' },
    ],
    notes: [
      "The Testcontainers import path follows smtp4dev's Testing guide (`from testcontainers.generic import GenericContainer`); other testcontainers-python releases used `from testcontainers.core.container import DockerContainer`.",
      'Publishing container ports on random host ports avoids clashes with a development smtp4dev already using 2525/5000.',
      'Poll the API instead of sleeping a fixed time, since SMTP processing is asynchronous.',
      'In smtp4dev 3.19.0 `GET /api/Messages` returns a paginated object: assert on `.json()["results"]` and clear with `DELETE /api/Messages/*` (a literal asterisk).',
      'The full interactive API reference is served at `http://localhost:5000/api` on the running container.',
    ],
  },
  {
    slug: 'xunit',
    name: 'xUnit (.NET)',
    short: 'Run smtp4dev from an xUnit fixture via Testcontainers and assert captured email through the API.',
    metaTitle: '.NET xUnit email tests with smtp4dev',
    metaDescription: 'Start smtp4dev with Testcontainers or a child process in xUnit, send test mail on localhost, then assert it via the smtp4dev REST API.',
    intro: "An xUnit test class can start smtp4dev once per test class through Testcontainers (or a spawned `smtp4dev` process) and expose the mapped SMTP port and API base URL. Tests send mail with `SmtpClient` or MailKit, poll `/api/Messages?pageSize=50` and assert on the matching message in `results`.",
    snippet: {
      language: 'csharp',
      label: 'EmailTests.cs',
      code: `using System.Net.Http.Json;
using System.Net.Mail;
using DotNet.Testcontainers.Builders;
using DotNet.Testcontainers.Containers;
using Xunit;

public class EmailTests : IAsyncLifetime
{
    private readonly IContainer _smtp4dev = new ContainerBuilder()
        .WithImage("rnwood/smtp4dev:v3")
        .WithPortBinding(80, true)
        .WithPortBinding(25, true)
        .WithWaitStrategy(Wait.ForUnixContainer().UntilHttpRequestIsSucceeded(r => r.ForPort(80)))
        .Build();

    private HttpClient _api = null!;
    private int _smtpPort;

    public async Task InitializeAsync()
    {
        await _smtp4dev.StartAsync();
        _smtpPort = _smtp4dev.GetMappedPublicPort(25);
        _api = new HttpClient { BaseAddress = new Uri($"http://localhost:{_smtp4dev.GetMappedPublicPort(80)}") };
    }

    [Fact]
    public async Task CapturesWelcomeEmail()
    {
        (await _api.DeleteAsync("/api/Messages/*")).EnsureSuccessStatusCode();

        using var smtp = new SmtpClient("localhost", _smtpPort);
        await smtp.SendMailAsync(new MailMessage("app@example.com", "user@example.com", "Welcome", "Hello from xUnit"));

        MessageSummary? captured = null;
        for (var attempt = 0; attempt < 20 && captured is null; attempt++)
        {
            var list = await _api.GetFromJsonAsync<MessageList>("/api/Messages?pageSize=50");
            captured = list?.Results.FirstOrDefault(m => m.Subject == "Welcome");
            if (captured is null) await Task.Delay(500);
        }

        Assert.NotNull(captured);
        Assert.Equal("app@example.com", captured!.From);
        var raw = await _api.GetStringAsync($"/api/Messages/{captured.Id}/raw");
        Assert.Contains("Hello from xUnit", raw);
    }

    public async Task DisposeAsync()
    {
        _api?.Dispose();
        await _smtp4dev.DisposeAsync();
    }

    private record MessageList(MessageSummary[] Results);

    private record MessageSummary(string Id, string Subject, string From, string[] To, DateTime ReceivedDate);
}`,
    },
    steps: [
      {
        title: 'Create the test project and add packages',
        text: 'Run `dotnet new xunit -n EmailTests`, then `dotnet add package Testcontainers`. Make sure Docker is available to the test run.',
      },
      {
        title: 'Start smtp4dev from the fixture',
        text: 'Build a container from `rnwood/smtp4dev:v3` with `WithPortBinding(80, true)` and `WithPortBinding(25, true)`, wait for HTTP on container port 80, and resolve host ports with `GetMappedPublicPort`. Alternatively start the binary with `Process.Start` using `--smtpport=2525 --urls=http://localhost:5000 --db= --nousersettings`.',
      },
      {
        title: 'Send mail and poll the API',
        text: "Clear old mail with `DELETE /api/Messages/*`, send a `MailMessage` with `new SmtpClient(\"localhost\", smtpPort)` (`EnableSsl = false`, no credentials) and poll `GET /api/Messages?pageSize=50`. The snippet's `MessageList` record maps the paginated `results` array and `MessageSummary` matches its camelCase fields.",
      },
      {
        title: 'Tear down',
        text: 'Dispose the `HttpClient` and call `DisposeAsync()` on the container in `DisposeAsync`; for a spawned process, kill it during teardown.',
      },
    ],
    officialDocs: [
      { label: 'xUnit.net getting started (v3)', url: 'https://xunit.net/docs/getting-started/v3/getting-started' },
      { label: 'Testcontainers for .NET docs', url: 'https://dotnet.testcontainers.org/' },
      { label: 'smtp4dev docs: Using smtp4dev in Automated Tests', url: 'https://github.com/smtp4dev/smtp4dev.github.io/blob/master/docs/Testing.md' },
    ],
    notes: [
      '`System.Net.Mail.SmtpClient` works for tests but Microsoft recommends MailKit for new application code; either client can send to smtp4dev on port 2525 without TLS or auth.',
      "smtp4dev's REST API returns camelCase JSON inside a paginated envelope (`results`, `currentPage`, `rowCount`); confirm the schema for your version in Swagger at `http://localhost:5000/api`. Use `DELETE /api/Messages/*` to clear all mail.",
      'Use random mapped host ports (`WithPortBinding(port, true)`) so tests do not clash with a development smtp4dev running on 2525/5000.',
      'Testcontainers requires a running Docker daemon, including in CI.',
    ],
  },
];

