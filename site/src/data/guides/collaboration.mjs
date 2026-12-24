export default [
  {
    slug: 'nextcloud',
    name: 'Nextcloud',
    short: "Configure Nextcloud's Email server settings to send test mail through smtp4dev.",
    metaTitle: 'Test Nextcloud emails with smtp4dev',
    metaDescription: "Set Nextcloud's Email server to SMTP for smtp4dev: host localhost, port 2525, encryption None / STARTTLS, authentication off, then Send test email.",
    intro: "Nextcloud uses its email server settings for password resets, share notifications and activity digests. Switch the send mode to SMTP, point it at smtp4dev without encryption, and use the Send test email button in Administration settings.",
    snippet: {
      language: 'php',
      label: 'config/config.php (or set the same keys with occ config:system:set)',
      code: "'mail_smtpmode'     => 'smtp',\n'mail_smtphost'     => 'localhost',\n'mail_smtpport'     => 2525,\n'mail_smtpsecure'   => '',\n'mail_from_address' => 'nextcloud',\n'mail_domain'       => 'example.com',\n'mail_smtpauth'     => false,",
    },
    steps: [
      {
        title: 'Open the Email server settings',
        text: 'As an administrator open your avatar menu » `Administration settings` and find the `Email server` section under Basic settings.',
      },
      {
        title: 'Choose SMTP and enter smtp4dev',
        text: 'Set Send mode to `SMTP`, Encryption to `None / STARTTLS`, From address to a local part and domain (e.g. `nextcloud` @ `example.com`), Server address Host `localhost` and Port `2525`. Leave `Authentication required` off (or on with `dev` / `dev`).',
      },
      {
        title: 'Save and send a test email',
        text: 'Click Save settings, then `Send test email`. The test goes to your own account email, so set that first under Personal info if needed; the message subject is `Email setting test` and it should appear in smtp4dev.',
      },
    ],
    officialDocs: [{ label: 'Nextcloud Admin Manual: Email', url: 'https://docs.nextcloud.com/server/latest/admin_manual/configuration_server/email_configuration.html' }],
    notes: [
      'Encryption `None / STARTTLS` still upgrades automatically if the server advertises STARTTLS; smtp4dev does not, so the connection stays plain.',
      'mail_smtphost must not include the port; keep mail_smtpport separate.',
      'If Nextcloud runs in Docker, use host.docker.internal as Host.',
    ],
  },
  {
    slug: 'discourse',
    name: 'Discourse',
    short: "Set DISCOURSE_SMTP_* variables in Discourse's app.yml and rebuild the container.",
    metaTitle: 'Test Discourse emails with smtp4dev',
    metaDescription: 'Route Discourse mail to smtp4dev from app.yml: DISCOURSE_SMTP_ADDRESS host.docker.internal, port 2525, STARTTLS false, then rebuild and test.',
    intro: "Discourse's official Docker install configures SMTP through environment variables in containers/app.yml. Point DISCOURSE_SMTP_ADDRESS at smtp4dev, disable STARTTLS, rebuild the container, then send a test email from the admin Email page.",
    snippet: {
      language: 'yaml',
      label: 'containers/app.yml (env section)',
      code: 'env:\n  DISCOURSE_SMTP_ADDRESS: host.docker.internal\n  DISCOURSE_SMTP_PORT: 2525\n  DISCOURSE_SMTP_USER_NAME: dev\n  DISCOURSE_SMTP_PASSWORD: "dev"\n  DISCOURSE_SMTP_ENABLE_START_TLS: false\n  DISCOURSE_NOTIFICATION_EMAIL: noreply@example.com',
    },
    steps: [
      {
        title: 'Edit app.yml',
        text: 'Edit `/var/discourse/containers/app.yml` and add the SMTP variables to the existing `env:` block: `DISCOURSE_SMTP_ADDRESS: host.docker.internal`, `DISCOURSE_SMTP_PORT: 2525`, `DISCOURSE_SMTP_USER_NAME: dev`, `DISCOURSE_SMTP_PASSWORD: "dev"` and `DISCOURSE_SMTP_ENABLE_START_TLS: false`.',
      },
      {
        title: 'Rebuild the container',
        text: 'Run `cd /var/discourse && ./launcher rebuild app` (or `./launcher destroy app && ./launcher start app` when only SMTP variables changed) so the container picks up the new environment.',
      },
      {
        title: 'Send a test email',
        text: 'As an admin open `Admin » Email`, use `Send Test Email` to your address, and check smtp4dev. Alternatively run `rake emails:test[you@example.com]` inside the container.',
      },
    ],
    officialDocs: [
      { label: 'Discourse Meta: Troubleshoot email on a new Discourse install', url: 'https://meta.discourse.org/t/troubleshoot-email-on-a-new-discourse-install/16326' },
      { label: 'Discourse Meta: Set environmental variables', url: 'https://meta.discourse.org/t/set-environmental-variables/270832' },
      { label: 'discourse_docker sample standalone.yml', url: 'https://github.com/discourse/discourse_docker/blob/main/samples/standalone.yml' },
    ],
    notes: [
      'Discourse runs in Docker, so localhost inside the container is not your host: use host.docker.internal (Docker Desktop) or the host gateway/routable IP on Linux.',
      'STARTTLS is enabled by default (DISCOURSE_SMTP_ENABLE_START_TLS: true); smtp4dev does not offer STARTTLS, so set it to false.',
      'Quote the password in app.yml so special characters like # are not treated as comments.',
    ],
  },
  {
    slug: 'phpbb',
    name: 'phpBB',
    short: "Switch phpBB's ACP email settings to SMTP and point them at smtp4dev.",
    metaTitle: 'Test phpBB emails with smtp4dev',
    metaDescription: "Set phpBB's ACP email settings to smtp4dev: Use SMTP server for email Yes, SMTP server address localhost, port 2525, PLAIN auth, then use the test email.",
    intro: "phpBB can send board email through PHP's mail function or a named SMTP server. In the Admin Control Panel's Email settings, turn on SMTP, enter smtp4dev's host and port without SSL, and use the built-in test email.",
    snippet: {
      language: 'text',
      label: 'ACP » General » Client communication » Email settings',
      code: 'Enable board-wide emails=Enabled\nUse SMTP server for email=Yes\nSMTP server address=localhost\nSMTP server port=2525\nAuthentication method for SMTP=PLAIN\nSMTP username=dev\nSMTP password=dev\nContact email address=forum@example.com',
    },
    steps: [
      {
        title: 'Open Email settings',
        text: 'Log in to the Admin Control Panel and go to the `General` tab, then `Client communication » Email settings`.',
      },
      {
        title: 'Enter SMTP details',
        text: 'Under General Settings set Enable board-wide emails to `Enabled` and fill Contact email address / From email address. Under SMTP Settings set `Use SMTP server for email` to `Yes`, SMTP server address `localhost` (no `ssl://` or `tls://` prefix), SMTP server port `2525`, Authentication method for SMTP `PLAIN`, SMTP username `dev`, SMTP password `dev`, then click Submit.',
      },
      {
        title: 'Send a test email',
        text: 'On the same Email settings page use the `Send a test email` button. phpBB emails the address of your admin account; the message should show up in smtp4dev.',
      },
    ],
    officialDocs: [
      { label: 'phpBB 3.3 documentation (PDF): Email settings', url: 'https://download.phpbb.com/pub/documentation/3.3/proteus_documentation.pdf' },
      { label: 'phpBB Knowledge Base: Email setup', url: 'https://www.phpbb.com/support/docs/en/3.3/kb/article/email-easy-setup-not-smtp' },
    ],
    notes: [
      'phpBB has no separate encryption toggle: plain host = no TLS; only prefix ssl:// or tls:// when your provider requires it.',
      'Authentication is only attempted when an SMTP username is set; leaving username/password blank also works with smtp4dev.',
      'If phpBB runs in Docker, use host.docker.internal as SMTP server address.',
    ],
  },
  {
    slug: 'nodebb',
    name: 'NodeBB',
    short: "Enable NodeBB's built-in SMTP transport in the ACP Email settings and aim it at smtp4dev.",
    metaTitle: 'Test NodeBB emails with smtp4dev',
    metaDescription: "Configure NodeBB's Email settings for smtp4dev: Custom Service, SMTP Host localhost, SMTP Port 2525, Connection security None, then Send Test Email.",
    intro: 'NodeBB sends confirmation, password-reset and digest email through its SMTP transport configured in the admin panel. Enable SMTP with a custom service pointing at smtp4dev, save, and use the Test SMTP Settings button.',
    snippet: {
      language: 'text',
      label: 'Admin » Settings » Email',
      code: 'Email Address=forum@example.com\nEnable SMTP Transport=On\nSelect a service=Custom Service\nSMTP Host=localhost\nSMTP Port=2525\nConnection security=None\nUsername=dev\nPassword=dev',
    },
    steps: [
      {
        title: 'Open the Email settings',
        text: 'As administrator open the ACP and go to `Settings » Email` (or `/admin/settings/email`). Set the `Email Address` (From) and `From Name`.',
      },
      {
        title: 'Configure the SMTP transport',
        text: 'Under `SMTP Transport` enable `Enable SMTP Transport`, choose `Custom Service`, and set SMTP Host `localhost`, SMTP Port `2525`, Connection security `None`, Username `dev` and Password `dev`. Save changes.',
      },
      {
        title: 'Send a test email',
        text: "Click `Test SMTP Settings` / `Send Test Email`. NodeBB emails the currently logged-in administrator's email address using the saved settings; check smtp4dev for the message.",
      },
    ],
    officialDocs: [
      { label: 'NodeBB docs: Emailer plugins and SMTP transport', url: 'https://docs.nodebb.org/configuring/plugins/emailers' },
      { label: 'NodeBB docs: The NodeBB config.json', url: 'https://docs.nodebb.org/configuring/config' },
    ],
    notes: [
      'Connection security must be None for smtp4dev; StartTLS/Encrypted will fail because smtp4dev has no TLS by default.',
      'If NodeBB runs in Docker, use host.docker.internal as SMTP Host.',
    ],
  },
  {
    slug: 'mattermost',
    name: 'Mattermost',
    short: "Set Mattermost's EmailSettings (config.json or System Console) to smtp4dev and test the connection.",
    metaTitle: 'Test Mattermost emails with smtp4dev',
    metaDescription: 'Point Mattermost EmailSettings at smtp4dev: SMTPServer localhost, SMTPPort 2525, EnableSMTPAuth false, ConnectionSecurity empty, then Test Connection.',
    intro: 'Mattermost sends password resets, invitations and notifications over SMTP configured in System Console or config.json. Set the SMTP server to smtp4dev with no connection security or auth, then use the Test Connection button.',
    snippet: {
      language: 'json',
      label: 'config/config.json (EmailSettings)',
      code: '"EmailSettings": {\n  "SendEmailNotifications": true,\n  "SMTPServer": "localhost",\n  "SMTPPort": "2525",\n  "EnableSMTPAuth": false,\n  "ConnectionSecurity": "",\n  "FeedbackName": "Mattermost",\n  "FeedbackEmail": "mattermost@example.com",\n  "ReplyToAddress": "mattermost@example.com"\n}',
    },
    steps: [
      {
        title: 'Open the SMTP settings',
        text: 'In the System Console go to `Environment » SMTP` (older versions group these under `Notifications » Email`). Alternatively edit `config/config.json` and add the `EmailSettings` keys shown above.',
      },
      {
        title: 'Set smtp4dev values',
        text: 'Set `SMTP Server` / `SMTPServer` to `localhost`, `SMTP Server Port` / `SMTPPort` to `2525`, clear Connection Security, leave Enable SMTP Authentication off, and set Notification Display Name and Notification Email Address. Enable `Send Email Notifications`.',
      },
      {
        title: 'Test and save',
        text: 'Click `Test Connection` under Connection Security; Mattermost sends a test email to your account and reports success or the error. Click Save.',
      },
    ],
    officialDocs: [
      { label: 'Mattermost docs: SMTP email setup', url: 'https://docs.mattermost.com/administration-guide/configure/smtp-email' },
      { label: 'Mattermost docs: Environment configuration settings (SMTP)', url: 'https://docs.mattermost.com/administration-guide/configure/environment-configuration-settings' },
    ],
    notes: [
      "ConnectionSecurity is an empty string for no encryption; TLS and STARTTLS will fail against smtp4dev's default plaintext listener.",
      'Config changes via config.json require a restart; every key can also be set with MM_EMAILSETTINGS_* environment variables (e.g. MM_EMAILSETTINGS_SMTPSERVER).',
      'If Mattermost runs in Docker, use host.docker.internal as SMTP Server.',
    ],
  },
  {
    slug: 'rocket-chat',
    name: 'Rocket.Chat',
    short: "Configure Rocket.Chat's Email SMTP settings to send invitations and test mail to smtp4dev.",
    metaTitle: 'Test Rocket.Chat emails with smtp4dev',
    metaDescription: "Set Rocket.Chat Email SMTP settings for smtp4dev: Protocol smtp, Host localhost, Port 2525, IgnoreTLS on, then click Send a test mail to my user.",
    intro: 'Rocket.Chat needs SMTP for invitations, verification emails, password resets and 2FA codes. In Manage » Workspace » Settings » Email, expand SMTP, point it at smtp4dev with IgnoreTLS enabled, and send yourself a test mail.',
    snippet: {
      language: 'text',
      label: 'Manage » Workspace » Settings » Email » SMTP',
      code: 'Protocol=smtp\nHost=localhost\nPort=2525\nIgnoreTLS=On\nPool=On\nUsername=dev\nPassword=dev\nFrom email=rocket@example.com',
    },
    steps: [
      {
        title: 'Open the SMTP settings',
        text: 'As an administrator go to `Manage » Workspace » Settings » Email` and expand the `SMTP` section.',
      },
      {
        title: 'Fill in smtp4dev values',
        text: 'Set Protocol to `smtp`, Host to `localhost`, Port to `2525`, keep `IgnoreTLS` on (this makes smtp the plain, unencrypted protocol), enter Username `dev`, Password `dev` and a From email, then click Save changes.',
      },
      {
        title: 'Send a test mail',
        text: 'Use `Send a test mail to my user` on the Email settings page. The message should arrive in smtp4dev at http://localhost:5000.',
      },
    ],
    officialDocs: [
      { label: 'Rocket.Chat docs: Configure email', url: 'https://docs.rocket.chat/docs/configure-email' },
      { label: 'Rocket.Chat docs: Email settings', url: 'https://docs.rocket.chat/docs/email' },
    ],
    notes: [
      "IgnoreTLS is on by default and only applies when Protocol is smtp; keep it on for smtp4dev. Choosing smtps turns on implicit TLS and will not work against smtp4dev's default plaintext listener.",
      'SMTP credentials are optional in Rocket.Chat (auth is only used when both Username and Password are set).',
      'If Rocket.Chat runs in Docker, use host.docker.internal as Host, or override the setting with OVERWRITE_SETTING_SMTP_Host.',
    ],
  },
];

