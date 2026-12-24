export default [
  {
    slug: 'n8n',
    name: 'n8n',
    short: 'Create an n8n SMTP credential for smtp4dev and send test mail with the Send Email node.',
    metaTitle: 'Test n8n emails with smtp4dev',
    metaDescription: 'Create an n8n SMTP credential for smtp4dev at localhost port 2525 with SSL/TLS off, then send mail from the Send Email node and confirm the capture.',
    intro: "n8n's Send Email node sends through an SMTP credential that holds host, port and encryption options. Point a credential at smtp4dev, test it, and run a workflow to capture the message.",
    snippet: {
      language: 'text',
      label: 'n8n SMTP credential',
      code: 'Credential: SMTP\nUser: n8n@example.com\nPassword: anything\nHost: localhost\nPort: 2525\nSSL/TLS: off\nDisable STARTTLS: on\nClient Host Name: (empty)',
    },
    steps: [
      {
        title: 'Create the SMTP credential',
        text: 'In n8n open **Credentials → Add credential**, search for **SMTP**, and fill: **User** any email such as `n8n@example.com`, **Password** any value (smtp4dev accepts any credentials by default), **Host** `localhost`, **Port** `2525`, **SSL/TLS** off, **Disable STARTTLS** on, **Client Host Name** empty.',
      },
      {
        title: 'Test the credential',
        text: 'Save the credential and click **Test** if your n8n version offers it; the test email is delivered to smtp4dev.',
      },
      {
        title: 'Send from a workflow',
        text: 'Add a **Send Email** node to a workflow, select the credential, set **From Email**, **To Email**, **Subject** and **Email Format** (`Text` or `HTML`), then click **Execute step**.',
      },
      {
        title: 'Verify in smtp4dev',
        text: 'Open `http://localhost:5000` or run `curl http://localhost:5000/api/messages`; the workflow email should be listed with its subject.',
      },
    ],
    officialDocs: [
      { label: 'n8n docs: Send Email credentials (SMTP)', url: 'https://docs.n8n.io/integrations/builtin/credentials/send-email/' },
      { label: 'n8n docs: Send Email node', url: 'https://docs.n8n.io/integrations/builtin/core-nodes/n8n-nodes-base.sendemail/' },
    ],
    notes: [
      'If n8n runs in Docker, use `host.docker.internal` (add `host-gateway` on Linux) or the smtp4dev Compose service name instead of `localhost`.',
      "Per n8n's credential docs, SSL/TLS on is for port 465 (implicit TLS) and STARTTLS is for port 587; for smtp4dev's plain listener use port 2525 with SSL/TLS off and Disable STARTTLS on.",
      'The Send Email node cannot set headers such as `In-Reply-To` or `References`, so sent mail will not thread in email clients.',
    ],
  },
  {
    slug: 'node-red',
    name: 'Node-RED',
    short: 'Configure the node-red-node-email e-mail output node to send messages to smtp4dev.',
    metaTitle: 'Test Node-RED emails with smtp4dev',
    metaDescription: 'Install node-red-node-email, configure an e-mail output node for smtp4dev on localhost port 2525 with secure connection off, send a message and inspect it.',
    intro: 'The `node-red-node-email` package adds an e-mail output node that sends `msg.payload` as the body with `msg.topic` as the subject. Configure its server settings for smtp4dev, inject a message, and check the captured email.',
    snippet: {
      language: 'text',
      label: 'e-mail output node settings',
      code: 'Node: email (output)\nTo: you@example.com\nServer: localhost\nPort: 2525\nUse secure connection.: unchecked\nAuth type: None',
    },
    steps: [
      {
        title: 'Install node-red-node-email',
        text: 'In the editor open **Menu → Manage palette → Install**, search for `node-red-node-email` and install it, or run `cd ~/.node-red && npm i node-red-node-email`.',
      },
      {
        title: 'Configure the email output node',
        text: 'Drag an **email** output node onto the canvas. Set **Server** `localhost`, **Port** `2525`, leave **Use secure connection.** unchecked, and set **Auth type** to `None` (or `Basic` with any userid/password, which smtp4dev accepts by default). Leave **To** blank to use `msg.to`.',
      },
      {
        title: 'Inject a message',
        text: 'Wire an **inject** node with `msg.topic` set to the subject and `msg.payload` set to the body text, then click its button. The node status shows `Message sent: ...` on success.',
      },
      {
        title: 'Verify in smtp4dev',
        text: 'Open `http://localhost:5000` or run `curl http://localhost:5000/api/messages` to see the captured email.',
      },
    ],
    officialDocs: [
      { label: 'node-red-node-email on Node-RED Flow Library', url: 'https://flows.nodered.org/node/node-red-node-email' },
      { label: 'Node-RED user guide: core nodes', url: 'https://nodered.org/docs/user-guide/nodes' },
    ],
    notes: [
      'If Node-RED runs in Docker, use `host.docker.internal` or the smtp4dev Compose service name for Server.',
      "The output node has no \"disable STARTTLS\" toggle; with smtp4dev's default TLS-off listener no STARTTLS is advertised, so plain delivery is used.",
      'The node\'s TLS option ("Check server certificate is valid") only matters when TLS is actually negotiated, for example after enabling TLS in smtp4dev with a self-signed certificate.',
    ],
  },
  {
    slug: 'home-assistant',
    name: 'Home Assistant',
    short: "Add Home Assistant's SMTP integration for smtp4dev and send notification emails from automations.",
    metaTitle: 'Test Home Assistant emails with smtp4dev',
    metaDescription: "Add Home Assistant's SMTP integration for smtp4dev at localhost port 2525 with connection security none, send a notification and verify the captured email.",
    intro: "Home Assistant's SMTP integration is added through the UI and creates a notify entity per recipient. Configure it for smtp4dev with connection security `none`, then call `notify.send_message` from an automation or developer action and inspect the result.",
    snippet: {
      language: 'yaml',
      label: 'Home Assistant automation action',
      code: 'actions:\n  - action: notify.send_message\n    target:\n      entity_id: notify.my_email\n    data:\n      title: "Test from Home Assistant"\n      message: "Captured by smtp4dev"',
    },
    steps: [
      {
        title: 'Add the SMTP integration',
        text: 'Go to **Settings → Devices & services → Add Integration**, search for **SMTP**, and select it.',
      },
      {
        title: 'Fill the setup form',
        text: 'Enter **Sender email** (e.g. `hass@example.com`), **Sender name** `Home Assistant`, **Host** `localhost`, **Port** `2525`, **Connection security** `none`, leave **Username**/**Password** empty (any credentials work with smtp4dev by default), and leave **Verify SSL certificate** unchecked. Submit.',
      },
      {
        title: 'Add a recipient',
        text: "Add at least one recipient email address in the integration's **Add recipient** step. A notify entity is created for it (for example `notify.my_email`).",
      },
      {
        title: 'Send and verify',
        text: 'Run the `notify.send_message` action with `target.entity_id: notify.my_email` (check the real ID in **Developer Tools → States**), or use the YAML action above in an automation, then check `http://localhost:5000` or `curl http://localhost:5000/api/messages`.',
      },
    ],
    officialDocs: [
      { label: 'Home Assistant SMTP integration', url: 'https://www.home-assistant.io/integrations/smtp/' },
      { label: 'Home Assistant smtp.send_message action', url: 'https://www.home-assistant.io/actions/smtp.send_message/' },
    ],
    caveat: "Home Assistant's current SMTP integration is configured through the UI config flow, not configuration.yaml; the legacy `notify: - platform: smtp` YAML is no longer the documented setup. The YAML snippet is an automation action that sends through the UI-created notify entity.",
    notes: [
      "If Home Assistant runs in a container or HA OS, `localhost` is Home Assistant itself; use the host's LAN IP (or `host.docker.internal` where available) so it reaches smtp4dev.",
      'The SMTP integration does not support OAuth 2.0 authentication.',
      "The notify entity ID is derived from the recipient's name, so confirm it under Developer Tools → States before using it in an automation.",
    ],
  },
  {
    slug: 'listmonk',
    name: 'Listmonk',
    short: "Configure Listmonk's SMTP settings to deliver campaigns and transactional mail to smtp4dev.",
    metaTitle: 'Test Listmonk emails with smtp4dev',
    metaDescription: "Configure Listmonk's SMTP settings for smtp4dev on localhost port 2525 with auth none and TLS off, send a test campaign, and confirm the message in smtp4dev.",
    intro: "Listmonk delivers campaigns, opt-in confirmations and transactional mail through SMTP servers configured in its admin UI. Current releases store these settings in the database under Settings → SMTP rather than in `config.toml`, so set them there and send a test campaign.",
    snippet: {
      language: 'text',
      label: 'Settings → SMTP',
      code: 'Host: localhost\nPort: 2525\nAuth protocol: none\nTLS: off (none)\nSkip TLS verification: off\nMax connections: 10\nRetries: 2',
    },
    steps: [
      {
        title: 'Open Settings → SMTP',
        text: 'In the Listmonk admin UI go to **Settings → SMTP**, enable the first SMTP server block, and fill Host `localhost`, Port `2525`, Auth protocol `none`, and TLS `none` (off). Leave username and password empty.',
      },
      {
        title: 'Save the settings',
        text: 'Save the page. Listmonk reloads these database-backed settings automatically when no campaign is running; otherwise restart the app.',
      },
      {
        title: 'Send a test message',
        text: 'Create a campaign under **Campaigns**, select a test list, and use **Send test** with your address (or send a transactional message through the API).',
      },
      {
        title: 'Verify in smtp4dev',
        text: 'Open `http://localhost:5000` or run `curl http://localhost:5000/api/messages`; the test campaign should be listed.',
      },
    ],
    officialDocs: [
      { label: 'Listmonk configuration docs', url: 'https://listmonk.app/docs/configuration/' },
      { label: 'Listmonk SMTP settings form (source)', url: 'https://github.com/knadh/listmonk/blob/master/static/admin/partials/settings/smtp.html' },
    ],
    caveat: 'Current Listmonk releases do not read `[smtp]` from `config.toml`; SMTP servers are configured in Settings → SMTP and stored in the database (an `smtp` JSON array). Older releases did use a `[smtp]` block in config.toml. Verified against Listmonk docs and source.',
    notes: [
      'If Listmonk runs in Docker, use `host.docker.internal` or the smtp4dev Compose service name for Host.',
      'Tutorials that show `[smtp]` in `config.toml` predate the move to database-backed settings.',
      'Multiple SMTP servers can be configured for rotation; a single one is enough for local testing.',
    ],
  },
  {
    slug: 'matomo',
    name: 'Matomo',
    short: "Set Matomo's [mail] SMTP transport to smtp4dev and confirm with core:test-email.",
    metaTitle: 'Test Matomo emails with smtp4dev',
    metaDescription: 'Configure Matomo to send email via smtp4dev at localhost port 2525 using [mail] transport = smtp and encryption = none, then run core:test-email to confirm.',
    intro: 'Matomo sends scheduled reports, alerts and password-reset mail through its `[mail]` settings in `config/config.ini.php`, which can also be edited under Email server settings. Point the SMTP transport at smtp4dev with no encryption or auth and send a test email from the console.',
    snippet: {
      language: 'ini',
      label: 'config/config.ini.php',
      code: '[mail]\ntransport = "smtp"\nhost = "localhost"\nport = 2525\nencryption = "none"',
    },
    steps: [
      {
        title: 'Configure through the UI',
        text: 'Go to **Administration → System → General settings → Email server settings**, tick **Use SMTP server for e-mail**, set **SMTP server address** `localhost`, **SMTP Port** `2525`, **SMTP encryption** `None`, **SMTP from address** (e.g. `matomo@example.com`) and authentication method `None`, then save.',
      },
      {
        title: 'Or edit config.ini.php',
        text: 'Add the `[mail]` block above to `config/config.ini.php`. Optionally set `[General] noreply_email_address = "matomo@example.com"` in the same file to control the From address.',
      },
      {
        title: 'Send a test email from the console',
        text: 'From the Matomo install directory run `./console core:test-email you@example.com`. It prints the SMTP conversation, and `Message sent to you@example.com` means it worked.',
      },
      {
        title: 'Verify in smtp4dev',
        text: 'Open `http://localhost:5000` or run `curl http://localhost:5000/api/messages` to inspect the captured test email.',
      },
    ],
    officialDocs: [
      { label: 'Matomo FAQ: send emails using an SMTP server', url: 'https://matomo.org/faq/how-to/faq_93/' },
      { label: 'Matomo developer docs: config.ini.php configuration', url: 'https://developer.matomo.org/guides/piwiks-ini-configuration' },
    ],
    notes: [
      'If Matomo runs in Docker, use `host.docker.internal` or the smtp4dev Compose service name for `host`.',
      '`encryption = "none"` disables Matomo\'s automatic STARTTLS upgrade for the SMTP connection.',
      'Leave `type`, `username` and `password` unset for no auth, or use any credentials since smtp4dev accepts them by default.',
    ],
  },
];

