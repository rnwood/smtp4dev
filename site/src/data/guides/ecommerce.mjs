export default [
  {
    slug: 'woocommerce',
    name: 'WooCommerce',
    short: 'Capture WooCommerce order, refund and account emails in smtp4dev via WP Mail SMTP.',
    metaTitle: 'Test WooCommerce emails with smtp4dev',
    metaDescription: 'Route WooCommerce order and account emails to smtp4dev through WP Mail SMTP: localhost SMTP, port 2525, encryption None, then preview and test an order.',
    intro: "WooCommerce has no SMTP settings of its own: order, refund and account emails all go through WordPress's wp_mail(). Configure WP Mail SMTP once, then test WooCommerce emails from the Emails screen and by placing a test order.",
    snippet: {
      language: 'text',
      label: 'WP Mail SMTP » Settings, then WooCommerce » Settings » Emails',
      code: '# WP Mail SMTP > Settings\nMailer=Other SMTP\nSMTP Host=localhost\nEncryption=None\nSMTP Port=2525\nAuthentication=Off\n# WooCommerce > Settings > Emails\nFrom address=shop@example.com',
    },
    steps: [
      {
        title: 'Configure WP Mail SMTP',
        text: 'Follow the WordPress guide: `WP Mail SMTP » Settings` → Mailer `Other SMTP`, SMTP Host `localhost`, Encryption `None`, SMTP Port `2525`, Authentication `Off`, and From Email set to your store address (e.g. `shop@example.com`). Save Settings.',
      },
      {
        title: 'Align the WooCommerce sender',
        text: 'Go to `WooCommerce » Settings » Emails`, set the store From address and From name at the bottom of the page, and click Save changes.',
      },
      {
        title: 'Send a preview test email',
        text: 'On the same Emails screen use the email preview controls: pick a template from the email selector and click `Send a test email` to your address. The message should arrive in smtp4dev.',
      },
      {
        title: 'Place a test order',
        text: 'Create a test order or check out with a test product, then look for the New order, Processing and Completed emails in smtp4dev. `WooCommerce » Status » Logs` with source `transactional-emails` shows whether each email was sent, disabled or skipped.',
      },
    ],
    officialDocs: [
      { label: 'WooCommerce: Email settings', url: 'https://woocommerce.com/document/configuring-woocommerce-settings/emails/' },
      { label: 'WooCommerce: Email troubleshooting (logs, testing)', url: 'https://woocommerce.com/document/email-faq' },
      { label: 'WP Mail SMTP: Other SMTP mailer', url: 'https://wpmailsmtp.com/docs/how-to-set-up-the-other-smtp-mailer-in-wp-mail-smtp/' },
    ],
    notes: [
      'Each WooCommerce email template has its own Enable this email notification toggle under WooCommerce » Settings » Emails.',
      'WooCommerce emails run on WP-Cron for some events; if a test order triggers nothing, visit WooCommerce » Status » Tools and run the cron/scheduled actions.',
      'If WordPress runs in Docker, set SMTP Host to host.docker.internal.',
    ],
  },
  {
    slug: 'magento-2',
    name: 'Magento 2 / Adobe Commerce',
    short: 'Use Magento’s native SMTP transport (2.4.6+) to send transactional email to smtp4dev.',
    metaTitle: 'Test Magento 2 emails with smtp4dev',
    metaDescription: 'Use Magento 2 native SMTP transport for smtp4dev: Host localhost, Port 2525, Auth NONE, SSL None, flush cache, then trigger an order or reset email.',
    intro: 'Since Magento 2.4.6 / Adobe Commerce 2.4.6, the Mail Sending Settings include a native SMTP transport. Configure it in the Admin or with bin/magento config:set, flush the config cache, and trigger a transactional email to see it in smtp4dev.',
    snippet: {
      language: 'bash',
      label: 'Native SMTP transport via CLI (Magento 2.4.6+)',
      code: 'bin/magento config:set system/smtp/transport smtp\nbin/magento config:set system/smtp/host localhost\nbin/magento config:set system/smtp/port 2525\nbin/magento config:set system/smtp/auth none\nbin/magento config:set system/smtp/ssl none\nbin/magento cache:flush',
    },
    steps: [
      {
        title: 'Open Mail Sending Settings',
        text: 'In the Admin go to `Stores » Settings » Configuration`, expand `Advanced` and choose `System`, then expand `Mail Sending Settings`.',
      },
      {
        title: 'Fill in the SMTP fields',
        text: 'Set Disable Email Communications to `No`, Transport to `SMTP`, Host to `localhost`, Port (25) to `2525`, Auth to `NONE` and SSL to `None` (add Username/Password `dev` / `dev` if you prefer, but Auth NONE needs neither). Set Return-Path to `No` and click Save Config.',
      },
      {
        title: 'Flush the cache',
        text: 'Go to `System » Cache Management` and click `Flush Magento Cache`, or run `bin/magento cache:flush`. Stale config keeps the old transport.',
      },
      {
        title: 'Trigger an email',
        text: 'Place a test order or use Forgot password on a customer account, then check smtp4dev. Magento has no test-email button in this section.',
      },
    ],
    officialDocs: [
      { label: 'Adobe Commerce: Configure email communications', url: 'https://experienceleague.adobe.com/en/docs/commerce-admin/systems/communications/email-communications' },
      { label: 'Adobe Commerce config reference: Advanced > System', url: 'https://experienceleague.adobe.com/en/docs/commerce-admin/config/advanced/system' },
    ],
    notes: [
      'The SMTP transport option only exists on Magento 2.4.6+; older versions need an SMTP extension or Sendmail.',
      'Config keys are system/smtp/transport, host, port, auth, ssl, username, password (scope: store view; CLI sets default scope).',
      'Email sending is queued in Magento 2.4+: ensure cron is running and check Marketing » Communications » Email Queue if nothing arrives.',
      'If Magento runs in Docker, use host.docker.internal as Host.',
    ],
  },
  {
    slug: 'prestashop',
    name: 'PrestaShop',
    short: "Choose custom SMTP parameters on PrestaShop's Email page and point them at smtp4dev.",
    metaTitle: 'Test PrestaShop emails with smtp4dev',
    metaDescription: 'Send PrestaShop email through smtp4dev: choose Set my own SMTP parameters, SMTP server localhost, port 2525, encryption None, then send a test.',
    intro: "PrestaShop can either use PHP's mail() function or its own SMTP settings on the Advanced Parameters » Email page. Select the custom SMTP option, enter smtp4dev as the server without encryption, save, and use the page's test-email form.",
    snippet: {
      language: 'text',
      label: 'Advanced Parameters » Email',
      code: 'Send emails to=Set my own SMTP parameters\nSMTP server=localhost\nSMTP username=dev\nSMTP password=dev\nEncryption=None\nPort=2525',
    },
    steps: [
      { title: 'Open the Email settings', text: 'In the PrestaShop back office go to `Advanced Parameters » Email` (labelled `E-mail` in some versions).' },
      {
        title: 'Select custom SMTP',
        text: 'Under `Send emails to` select `Set my own SMTP parameters`. In the SMTP section set SMTP server `localhost`, SMTP username `dev`, SMTP password `dev`, Encryption `None` and Port `2525`.',
      },
      {
        title: 'Save and test',
        text: 'Click Save. In the `Test your email configuration` section at the bottom, enter your address in `Send a test email to` and click `Send a test email`. Check the message in smtp4dev.',
      },
    ],
    officialDocs: [
      { label: 'PrestaShop 8 docs: Email', url: 'https://docs.prestashop-project.org/v.8-documentation/user-guide/configuring-shop/advanced-parameters/email' },
      { label: 'PrestaShop Help Center: Send emails via SMTP', url: 'https://help-center.prestashop.com/hc/en-us/articles/11522176348946--Send-emails-via-SMTP-from-your-personal-email-account' },
    ],
    notes: [
      'The SMTP fields only appear after selecting the custom SMTP parameters option; label wording (E-mail vs Email, SMTP user vs SMTP username) varies slightly by version.',
      'If PrestaShop runs in Docker, use host.docker.internal as SMTP server.',
    ],
  },
  {
    slug: 'odoo',
    name: 'Odoo',
    short: 'Add a custom outgoing mail server record in Odoo that points at smtp4dev.',
    metaTitle: 'Test Odoo emails with smtp4dev',
    metaDescription: 'Add an Odoo outgoing mail server for smtp4dev: SMTP Server localhost, SMTP Port 2525, Connection Encryption None, then click Test Connection.',
    intro: 'Odoo sends notifications, quotations and password resets through outgoing mail server records. Enable custom email servers, create a record pointing at smtp4dev with no encryption, and use the Test Connection button to confirm.',
    snippet: {
      language: 'text',
      label: 'Settings » Emails » Outgoing Email Servers » New',
      code: 'Authenticate with=Username\nSMTP Server=localhost\nSMTP Port=2525\nConnection Encryption=None\nUsername=dev\nPassword=dev\nPriority=1',
    },
    steps: [
      {
        title: 'Enable custom email servers',
        text: 'Open `Settings`, find the `Emails` section and enable `Use Custom Email Servers`, then click Save.',
      },
      {
        title: 'Create the outgoing server',
        text: 'Back in the Emails section click `Outgoing Email Servers` and then `New`. Enter a Name and Priority (lower is tried first). Set Authenticate with to `Username`, SMTP Server `localhost`, SMTP Port `2525`, Connection Encryption `None`, and Username/Password `dev` / `dev`.',
      },
      {
        title: 'Test the connection',
        text: 'Click `Test Connection` at the top of the form. A `Connection Test Successful!` message confirms Odoo reached smtp4dev. Click Save.',
      },
      {
        title: 'Check a real message',
        text: 'Send a quotation by email or trigger a password reset, then view the message in smtp4dev.',
      },
    ],
    officialDocs: [{ label: 'Odoo 20 docs: Manage outbound messages', url: 'https://www.odoo.com/documentation/20.0/applications/general/email_communication/email_servers_outbound.html' }],
    notes: [
      "Set FROM Filtering to your company's alias domain (or leave it empty) so Odoo accepts the sender; with developer mode the same list is under Settings » Technical » Email » Outgoing Mail Servers.",
      'If Odoo runs in Docker, use host.docker.internal as SMTP Server.',
    ],
  },
  {
    slug: 'erpnext-frappe',
    name: 'ERPNext / Frappe',
    short: 'Point a Frappe/ERPNext Email Account or site_config.json at smtp4dev.',
    metaTitle: 'Test ERPNext / Frappe emails with smtp4dev',
    metaDescription: 'Point ERPNext and Frappe email at smtp4dev: Outgoing Server localhost, Port 2525, Use TLS off, authentication disabled, then trigger a test mail.',
    intro: "ERPNext and Frappe send all outgoing mail through outgoing Email Accounts (SMTP). You can configure one in Desk under Settings » Email Account, or supply low-level defaults in the site's site_config.json; either way smtp4dev captures the queued email.",
    snippet: {
      language: 'json',
      label: 'sites/<site>/site_config.json (low-level outgoing defaults)',
      code: '{\n  "mail_server": "localhost",\n  "mail_port": 2525,\n  "auto_email_id": "erpnext@example.com",\n  "use_tls": 0,\n  "use_ssl": 0,\n  "disable_mail_smtp_authentication": 1\n}',
    },
    steps: [
      {
        title: 'Open or create an Email Account',
        text: 'In Desk search for `Email Account` and open your default outgoing account (or create one). Enter the Email Address (e.g. `erpnext@example.com`) and, under Authentication, a Password such as `dev`.',
      },
      {
        title: 'Set Outgoing (SMTP) Settings',
        text: 'Tick `Enable Outgoing` and `Default Outgoing`. Set `Outgoing Server` to `localhost`, `Port` to `2525`, leave `Use TLS` and `Use SSL` unchecked, and tick `Disable SMTP server authentication` (or use `dev` / `dev`). Save.',
      },
      {
        title: 'Trigger an email',
        text: 'Create a new User with `Send Welcome Email` ticked, or send an email from any document. Frappe queues it in the Email Queue and the scheduler sends it to smtp4dev.',
      },
      {
        title: 'Verify',
        text: 'Check smtp4dev for the message. If the Email Queue still shows the email as Not Sent, run `bench --site <site> scheduler` or send it from the queue with Send Now.',
      },
    ],
    officialDocs: [
      { label: 'ERPNext docs: Email Account', url: 'https://docs.frappe.io/erpnext/user/manual/en/email-account' },
      { label: 'Frappe Framework docs: Site Config (outgoing email keys)', url: 'https://docs.frappe.io/framework/user/en/basics/site_config' },
    ],
    notes: [
      "If the account's Use TLS/Use SSL fields are greyed out, they are inherited from a linked Email Domain; set them on the domain or clear the Domain field.",
      'site_config.json keys are read from mail_server onwards only when no Email Account overrides them; the snippet above disables TLS and auth to suit smtp4dev defaults.',
      'If the site runs in Docker, use host.docker.internal as Outgoing Server.',
    ],
  },
];

