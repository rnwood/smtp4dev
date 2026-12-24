export default [
  {
    slug: 'wordpress',
    name: 'WordPress (WP Mail SMTP)',
    short: "Send all WordPress transactional email to smtp4dev with WP Mail SMTP's Other SMTP mailer.",
    metaTitle: 'Test WordPress emails with smtp4dev',
    metaDescription: "Point WordPress at smtp4dev with WP Mail SMTP's Other SMTP mailer: SMTP Host localhost, SMTP port 2525, encryption None and authentication off.",
    intro: "WordPress sends mail through PHP's mail() function by default, which rarely reaches smtp4dev. Install WP Mail SMTP, choose the Other SMTP mailer and point it at smtp4dev's SMTP listener, then confirm with the built-in Email Test.",
    snippet: {
      language: 'text',
      label: 'WP Mail SMTP » Settings (Other SMTP fields)',
      code: 'From Email=wordpress@example.com\nMailer=Other SMTP\nSMTP Host=localhost\nEncryption=None\nSMTP Port=2525\nAuthentication=Off',
    },
    steps: [
      {
        title: 'Open the WP Mail SMTP settings',
        text: 'Install and activate WP Mail SMTP, then go to `WP Mail SMTP » Settings` and open the General tab. Set Mailer to `Other SMTP`.',
      },
      {
        title: 'Fill in the Other SMTP fields',
        text: "Set From Email (e.g. `wordpress@example.com`), SMTP Host `localhost`, Encryption `None`, SMTP Port `2525` (or `25` if smtp4dev runs on the default port) and turn Authentication `Off` (or `On` with `dev` / `dev`). Click Save Settings.",
      },
      {
        title: 'Send a test email',
        text: 'Go to `WP Mail SMTP » Tools` and open the Email Test tab. Enter any address in Send To, leave HTML on and click `Send Email`. The message should appear at http://localhost:5000.',
      },
    ],
    officialDocs: [
      { label: 'WP Mail SMTP: Set up the Other SMTP mailer', url: 'https://wpmailsmtp.com/docs/how-to-set-up-the-other-smtp-mailer-in-wp-mail-smtp/' },
      { label: 'WP Mail SMTP: Send a test email', url: 'https://wpmailsmtp.com/docs/how-to-send-a-test-email-in-wp-mail-smtp' },
    ],
    notes: [
      'Choosing Encryption = None can auto-fill SMTP Port 25; overwrite it with 2525 when smtp4dev was started with --smtpport=2525.',
      "If WordPress runs in Docker, use host.docker.internal (or smtp4dev's service name on a shared Docker network) as SMTP Host instead of localhost.",
    ],
  },
  {
    slug: 'drupal',
    name: 'Drupal (SMTP Authentication Support)',
    short: 'Send Drupal mail to smtp4dev through the SMTP Authentication Support contrib module.',
    metaTitle: 'Test Drupal emails with smtp4dev',
    metaDescription: 'Send Drupal mail to smtp4dev with the SMTP Authentication Support module: SMTP server localhost, port 2525, encryption No, built-in test email.',
    intro: "The SMTP Authentication Support module replaces PHP's mail() with a direct SMTP connection. Turn it on at /admin/config/system/smtp, point it at smtp4dev without encryption, and use the module's own test email form.",
    snippet: {
      language: 'text',
      label: '/admin/config/system/smtp (SMTP Authentication Support)',
      code: 'Set SMTP as the default mailsystem=On\nSMTP server=localhost\nSMTP port=2525\nUse encrypted protocol=No\nUsername=dev\nPassword=dev\nE-mail from address=drupal@example.com',
    },
    steps: [
      {
        title: 'Install and open the module settings',
        text: 'Run `composer require drupal/smtp` and `drush en smtp`, then go to `/admin/config/system/smtp` (Manage » Configuration » System » SMTP Authentication Support).',
      },
      {
        title: 'Enter the SMTP server values',
        text: 'Under Install options set `Set SMTP as the default mailsystem` to `On`. Under SMTP server settings enter SMTP server `localhost`, leave SMTP backup server blank, set SMTP port `2525` and Use encrypted protocol `No`.',
      },
      {
        title: 'Set authentication and sender',
        text: 'Under SMTP Authentication enter Username `dev` and Password `dev` (smtp4dev accepts any login), then set E-mail from address and E-mail from name under E-mail options. Click Save configuration.',
      },
      {
        title: 'Send a test email',
        text: 'Open `/admin/config/system/smtp/test`, enter your address in `E-mail address to send a test e-mail to` and submit. Check the message in smtp4dev.',
      },
    ],
    officialDocs: [{ label: 'Drupal.org: SMTP Authentication Support module', url: 'https://www.drupal.org/project/smtp' }],
    notes: [
      'If the Mail System module is enabled, the SMTP on/off switch is managed there; make sure the default mail system is SMTPMailSystem.',
      "Set Log level to Debug on the settings form to print the full SMTP conversation to Drupal's log when mail fails.",
      'If Drupal runs in Docker (e.g. DDEV, Lando), use host.docker.internal instead of localhost.',
    ],
  },
  {
    slug: 'joomla',
    name: 'Joomla',
    short: "Switch Joomla's Global Configuration mailer to SMTP and point it at smtp4dev.",
    metaTitle: 'Test Joomla emails with smtp4dev',
    metaDescription: "Point Joomla's Global Configuration mail settings at smtp4dev: Mailer SMTP, SMTP Host localhost, SMTP Port 2525, SMTP Security None, then Send Test Mail.",
    intro: 'Joomla sends system email with PHP Mail by default; switching the Mailer to SMTP makes it talk directly to smtp4dev. All settings live under System » Global Configuration » Server tab » Mail, with a Send Test Mail button on the same screen.',
    snippet: {
      language: 'text',
      label: 'System » Global Configuration » Server » Mail',
      code: 'Send Mail=Yes\nMailer=SMTP\nFrom Email=joomla@example.com\nSMTP Host=localhost\nSMTP Port=2525\nSMTP Security=None\nSMTP Authentication=No',
    },
    steps: [
      {
        title: 'Open the Mail settings',
        text: 'In the Joomla administrator go to `System » Global Configuration` and open the Server tab, then the Mail panel (on Joomla 3: Global Configuration » Server tab).',
      },
      {
        title: 'Set SMTP to smtp4dev',
        text: 'Set Send Mail to `Yes`, Mailer to `SMTP`, From Email and From Name, then SMTP Host `localhost`, SMTP Port `2525` and SMTP Security `None`. Leave SMTP Authentication `No` (or `Yes` with `dev` / `dev`).',
      },
      {
        title: 'Save and send a test mail',
        text: 'Click Save, then click `Send Test Mail` in the toolbar. Joomla sends the test to the email address of the currently logged-in administrator; confirm it in smtp4dev.',
      },
    ],
    officialDocs: [
      { label: 'Joomla User Guide: Global Configuration', url: 'https://guide.joomla.org/user-guide/configuration/configuration-global-configuration' },
      { label: 'Joomla Docs: Global Configuration (Help4.x)', url: 'https://docs.joomla.org/Help4.x:Site_Global_Configuration/en' },
    ],
    notes: [
      'SMTP fields only appear after Mailer is set to SMTP; SMTP Username and Password only appear when SMTP Authentication is Yes.',
      'Joomla saves these values in configuration.php ($mailer, $smtphost, $smtpport, $smtpsecure, $smtpauth).',
      'If Joomla runs in Docker, use host.docker.internal as SMTP Host.',
    ],
  },
  {
    slug: 'ghost',
    name: 'Ghost',
    short: "Add an SMTP mail block to Ghost's config.production.json pointing at smtp4dev.",
    metaTitle: 'Test Ghost emails with smtp4dev',
    metaDescription: "Add an SMTP mail block to Ghost's config.production.json for smtp4dev: host localhost, port 2525, secure false, then run ghost restart and test.",
    intro: 'Ghost sends invitations, password resets and member sign-in links through the mail block in config.production.json, using Nodemailer under the hood. Add an SMTP transport aimed at smtp4dev and restart Ghost to load it.',
    snippet: {
      language: 'json',
      label: 'config.production.json (or config.development.json)',
      code: '"mail": {\n  "from": "Ghost <noreply@example.com>",\n  "transport": "SMTP",\n  "options": {\n    "host": "localhost",\n    "port": 2525,\n    "secure": false,\n    "auth": { "user": "dev", "pass": "dev" }\n  }\n}',
    },
    steps: [
      {
        title: 'Edit the Ghost config file',
        text: 'Open `config.production.json` in the Ghost root directory (use `config.development.json` for local development) and add the `mail` block alongside the existing `url` and `database` blocks. Keep the file valid JSON.',
      },
      {
        title: 'Point it at smtp4dev',
        text: 'Set `transport` to `SMTP`, `options.host` to `localhost`, `options.port` to `2525`, `options.secure` to `false` and `auth.user` / `auth.pass` to `dev` / `dev` (smtp4dev accepts any credentials). Set `mail.from` to the sender address you want to see.',
      },
      { title: 'Restart Ghost', text: 'Run `ghost restart` so the new configuration is loaded. Configuration changes are not picked up without a restart.' },
      {
        title: 'Trigger transactional email',
        text: 'In Ghost Admin go to Settings » Staff and invite a staff user, or sign out and use Forgot password on the login screen. The invitation or reset email should appear in smtp4dev.',
      },
    ],
    officialDocs: [{ label: 'Ghost Developer Docs: Configuration (mail)', url: 'https://docs.ghost.org/config' }],
    notes: [
      'Docker users can skip the JSON file and set environment variables instead: mail__transport=SMTP, mail__options__host=host.docker.internal, mail__options__port=2525, mail__options__secure=false, mail__options__auth__user=dev, mail__options__auth__pass=dev, mail__from=noreply@example.com.',
      'Only transactional mail uses this block; bulk newsletters need a separate bulk-mail provider configuration and are not delivered by smtp4dev.',
    ],
  },
  {
    slug: 'mediawiki',
    name: 'MediaWiki',
    short: 'Configure $wgSMTP in LocalSettings.php so MediaWiki sends mail to smtp4dev.',
    metaTitle: 'Test MediaWiki emails with smtp4dev',
    metaDescription: 'Configure $wgSMTP in LocalSettings.php for smtp4dev: host localhost, port 2525, auth dev/dev, then verify with Special:PasswordReset or EmailUser.',
    intro: "MediaWiki can hand mail to an SMTP server through the $wgSMTP array in LocalSettings.php instead of PHP's mail(). Set the host, port and credentials for smtp4dev, then trigger a password-reset email to verify delivery.",
    snippet: {
      language: 'php',
      label: 'LocalSettings.php',
      code: "$wgEnableEmail = true;\n$wgEmergencyContact = 'wiki@example.com';\n$wgPasswordSender = 'wiki@example.com';\n$wgSMTP = [\n    'host'     => 'localhost',   // plain SMTP: no tls:// or ssl:// prefix\n    'IDHost'   => 'example.com', // domain used in the Message-ID header\n    'port'     => 2525,\n    'auth'     => true,\n    'username' => 'dev',\n    'password' => 'dev',\n];",
    },
    steps: [
      {
        title: 'Add $wgSMTP to LocalSettings.php',
        text: 'At the end of `LocalSettings.php` add the `$wgSMTP` array with `host` set to `localhost` (no `tls://` or `ssl://` prefix for plain SMTP), `port` `2525`, `auth` `true`, and `username` / `password` `dev` / `dev` (smtp4dev accepts any credentials).',
      },
      {
        title: 'Enable email and sender addresses',
        text: 'Keep `$wgEnableEmail = true` and set `$wgEmergencyContact` and `$wgPasswordSender` to addresses that exist on your test wiki.',
      },
      {
        title: 'Trigger a wiki email',
        text: 'Open `Special:PasswordReset` (or `Special:EmailUser`) for an account with a confirmed email address and submit the form. MediaWiki sends the message through smtp4dev.',
      },
      {
        title: 'Check smtp4dev',
        text: 'Open http://localhost:5000 and confirm the password-reset or user email arrived. MediaWiki has no separate test-email button.',
      },
    ],
    officialDocs: [
      { label: 'MediaWiki manual: $wgSMTP', url: 'https://www.mediawiki.org/wiki/Manual:$wgSMTP' },
      { label: 'MediaWiki manual: Email', url: 'https://www.mediawiki.org/wiki/Manual:Email' },
    ],
    notes: [
      'Remove any set_include_path() calls from LocalSettings.php if SMTP fails with Net/Socket.php errors.',
      'For TLS/SSL later, prefix host with tls:// or ssl:// and raise the port.',
      'If MediaWiki runs in Docker, use host.docker.internal as host.',
    ],
  },
  {
    slug: 'moodle',
    name: 'Moodle',
    short: "Configure Moodle's outgoing mail to use smtp4dev and verify with its built-in test page.",
    metaTitle: 'Test Moodle emails with smtp4dev',
    metaDescription: 'Set Moodle outgoing mail to smtp4dev: SMTP hosts localhost:2525, SMTP security None, blank credentials, then run the built-in outgoing mail test.',
    intro: "Moodle sends forum posts, assignment feedback and password resets through its outgoing mail configuration. Enter smtp4dev as the SMTP host with security disabled, then use Moodle's own test page to verify the connection.",
    snippet: {
      language: 'text',
      label: 'Site administration » Server » Email » Outgoing mail configuration',
      code: 'SMTP hosts=localhost:2525\nSMTP security=None\nSMTP username=(blank)\nSMTP password=(blank)\nNo-reply address=noreply@example.com',
    },
    steps: [
      { title: 'Open outgoing mail configuration', text: 'As an administrator go to `Site administration » Server » Email » Outgoing mail configuration`.' },
      {
        title: 'Enter the smtp4dev host',
        text: 'Set SMTP hosts to `localhost:2525` (host and port go in the same field), SMTP security to `None`, and leave SMTP username and password blank so Moodle does not authenticate. Set No-reply address and click Save changes.',
      },
      { title: 'Run the mail test', text: 'At the bottom of the page click the `Test outgoing mail configuration` link, enter your address and click `Send a test message`.' },
      {
        title: 'Verify the result',
        text: 'A success message plus the test email in smtp4dev confirms the setup. If sending fails, the test page prints the SMTP conversation.',
      },
    ],
    officialDocs: [{ label: 'MoodleDocs: Mail configuration', url: 'https://docs.moodle.org/en/Mail_configuration' }],
    notes: [
      'If config.php sets $CFG->noemailever = true, Moodle discards all outgoing mail.',
      'Forum and notification emails are often sent by cron; make sure cron runs before expecting them.',
      'If Moodle runs in Docker, use host.docker.internal:2525 as SMTP hosts.',
    ],
  },
  {
    slug: 'flarum',
    name: 'Flarum',
    short: "Configure the SMTP driver on Flarum's admin Email page to send through smtp4dev.",
    metaTitle: 'Test Flarum emails with smtp4dev',
    metaDescription: "Configure Flarum's admin Email page for smtp4dev: driver SMTP, Host localhost, Port 2525, Encryption None, then click Send Test Mail to confirm.",
    intro: "Flarum needs working email for account activation, password resets and notifications. On the admin dashboard's Email page, choose the SMTP driver, point it at smtp4dev with encryption disabled, and use Send Test Mail.",
    snippet: {
      language: 'text',
      label: 'Admin dashboard » Email',
      code: 'Driver=SMTP\nHost=localhost\nPort=2525\nEncryption=None\nUsername=dev\nPassword=dev\nSender=forum@example.com',
    },
    steps: [
      {
        title: 'Open the Email page',
        text: 'Log in as administrator and open the admin dashboard, then go to `Email`. Under `Choose a Driver` select `SMTP`.',
      },
      {
        title: 'Enter SMTP settings',
        text: 'Under SMTP Settings set Host `localhost`, Port `2525`, Encryption `None`, Username `dev` and Password `dev`. Set the Sender address under Addresses, then click Save changes.',
      },
      {
        title: 'Send the test mail',
        text: "In the `Send Test Mail` section click `Send`. Flarum emails your own account using the saved configuration; the message should appear in smtp4dev.",
      },
    ],
    officialDocs: [
      { label: 'Flarum docs: Email configuration', url: 'https://docs.flarum.org/mail/' },
      { label: 'Flarum 1.x docs: Email configuration', url: 'https://docs.flarum.org/1.x/mail/' },
    ],
    notes: [
      'The Encryption options are None, TLS and SSL; keep None for smtp4dev (it does not advertise STARTTLS).',
      'Notification emails are queued, so the Flarum scheduler/cron and queue worker must be running for them to be sent.',
      'If Flarum runs in Docker, use host.docker.internal as Host.',
    ],
  },
];

