export default [
  {
    slug: 'jenkins',
    name: 'Jenkins',
    short: 'Point Jenkins and the Email Extension plugin at smtp4dev to capture build notifications locally.',
    metaTitle: 'Test Jenkins emails with smtp4dev',
    metaDescription: 'Send Jenkins build and pipeline notifications to smtp4dev on localhost port 2525: set the SMTP server in Configure System, leave auth and SSL off.',
    intro: 'Jenkins sends build notifications through the Mailer plugin (E-mail Notification) and the Email Extension plugin (Extended E-mail Notification), each with its own SMTP settings. Point both at smtp4dev on localhost:2525, run a build or the built-in test, and inspect the captured message in the web UI.',
    snippet: {
      language: 'text',
      label: 'Manage Jenkins → System (E-mail Notification / Extended E-mail Notification)',
      code: 'SMTP server: localhost\nAdvanced → SMTP Port: 2525\nUse SMTP Authentication: unchecked\nUse SSL: unchecked\nUse TLS: unchecked\nDefault user e-mail suffix: @example.com',
    },
    steps: [
      {
        title: 'Install Email Extension',
        text: 'Install the **Email Extension** plugin (`email-ext`) if you need custom triggers; the Mailer plugin provides the basic E-mail Notification settings.',
      },
      {
        title: 'Configure E-mail Notification',
        text: 'Go to **Manage Jenkins → System** (Configure System) and fill **E-mail Notification**: SMTP server `localhost`, then **Advanced** → SMTP Port `2525`; uncheck Use SSL and Use TLS and leave Use SMTP Authentication off. Use **Test configuration by sending test e-mail** to confirm.',
      },
      {
        title: 'Configure Extended E-mail Notification',
        text: 'On the same page set **Extended E-mail Notification** the same way: SMTP server `localhost`, Advanced → SMTP Port `2525`, SSL/TLS and authentication off, plus a Default user e-mail suffix such as `@example.com`.',
      },
      {
        title: 'Trigger and verify',
        text: "Add the post-build action **Editable Email Notification** to a job (or call `emailext to: 'dev@example.com', subject: 'Build ${BUILD_NUMBER}', body: 'See smtp4dev'` in a Pipeline), run a build, then open `http://localhost:5000` or run `curl http://localhost:5000/api/messages`.",
      },
    ],
    officialDocs: [
      { label: 'Jenkins Mailer plugin', url: 'https://plugins.jenkins.io/mailer/' },
      { label: 'Jenkins Email Extension plugin', url: 'https://plugins.jenkins.io/email-ext/' },
      { label: 'Pipeline step reference: emailext', url: 'https://www.jenkins.io/doc/pipeline/steps/email-ext/' },
    ],
    notes: [
      'Email Extension has its own SMTP configuration; setting only E-mail Notification does not configure `emailext`.',
      'If Jenkins runs in a container, use `host.docker.internal` (Docker Desktop) or the host gateway/service name instead of `localhost`.',
      '`localhost` and port 2525 assume smtp4dev was started with `--smtpport=2525` or `-p 2525:25`.',
    ],
  },
  {
    slug: 'gitlab',
    name: 'GitLab (Omnibus)',
    short: 'Route GitLab Self-Managed notification email to smtp4dev through gitlab.rb SMTP settings.',
    metaTitle: 'Test GitLab emails with smtp4dev',
    metaDescription: 'Route GitLab Omnibus notification email to smtp4dev at localhost port 2525 from /etc/gitlab/gitlab.rb, with TLS and auth off, then reconfigure and inspect.',
    intro: "GitLab Self-Managed (Omnibus) sends notification, password-reset and admin email through Rails SMTP settings in `/etc/gitlab/gitlab.rb`. Add a `gitlab_rails['smtp_*']` block for smtp4dev, reconfigure, and check the captured message in the web UI or API.",
    snippet: {
      language: 'ruby',
      label: '/etc/gitlab/gitlab.rb',
      code: "gitlab_rails['smtp_enable'] = true\ngitlab_rails['smtp_address'] = \"localhost\"\ngitlab_rails['smtp_port'] = 2525\ngitlab_rails['smtp_domain'] = \"localhost\"\ngitlab_rails['smtp_tls'] = false\ngitlab_rails['smtp_ssl'] = false\ngitlab_rails['smtp_enable_starttls_auto'] = false\ngitlab_rails['smtp_openssl_verify_mode'] = 'none'\ngitlab_rails['gitlab_email_from'] = 'gitlab@example.com'",
    },
    steps: [
      {
        title: 'Edit gitlab.rb',
        text: 'Add the block above to `/etc/gitlab/gitlab.rb`. Omit `smtp_user_name`, `smtp_password` and `smtp_authentication` so Rails connects without SMTP auth.',
      },
      {
        title: 'Reconfigure GitLab',
        text: 'Run `sudo gitlab-ctl reconfigure`. SMTP is used by Sidekiq, so the configuration must be applied by reconfigure rather than a file-only change.',
      },
      {
        title: 'Send a test email',
        text: "Run `sudo gitlab-rails console`, then `Notify.test_email('you@example.com', 'GitLab test', 'Hello from GitLab').deliver_now`, or trigger a password reset for a user.",
      },
      {
        title: 'Verify in smtp4dev',
        text: 'Open `http://localhost:5000` or run `curl http://localhost:5000/api/messages`; the test message should appear with the subject you passed.',
      },
    ],
    officialDocs: [
      { label: 'GitLab SMTP settings', url: 'https://docs.gitlab.com/omnibus/settings/smtp/' },
      { label: 'GitLab Omnibus configuration options', url: 'https://docs.gitlab.com/omnibus/settings/configuration/' },
    ],
    notes: [
      'In the GitLab Docker image, `localhost` is the GitLab container: set `smtp_address` to `host.docker.internal` (with `extra_hosts: ["host.docker.internal:host-gateway"]` on Linux) or the smtp4dev Compose service name.',
      'smtp4dev must listen on an interface reachable from the GitLab container, not only 127.0.0.1 on the host.',
      "`smtp_tls = true` is for implicit TLS on port 465 only; keep all TLS options false for smtp4dev's default TLS-off listener.",
    ],
  },
  {
    slug: 'gitea',
    name: 'Gitea',
    short: "Configure Gitea's [mailer] section to send test and notification email to smtp4dev.",
    metaTitle: 'Test Gitea emails with smtp4dev',
    metaDescription: "Point Gitea's [mailer] in app.ini at smtp4dev on localhost port 2525 with PROTOCOL = smtp and no TLS, then send a test email from Site Administration.",
    intro: 'Gitea sends activation, notification and password-reset email through the `[mailer]` section of `app.ini`. Set `PROTOCOL = smtp` with smtp4dev’s host and port, restart Gitea, and use the built-in test mailer button to confirm delivery.',
    snippet: {
      language: 'ini',
      label: 'custom/conf/app.ini',
      code: '[mailer]\nENABLED = true\nPROTOCOL = smtp\nSMTP_ADDR = localhost\nSMTP_PORT = 2525\nFROM = gitea@example.com',
    },
    steps: [
      {
        title: 'Edit app.ini',
        text: 'Edit `custom/conf/app.ini` (`/data/gitea/conf/app.ini` in the official Docker image) and add the `[mailer]` settings above. Leave `USER`/`PASSWD` unset for no auth; `PROTOCOL = smtp` means no encryption.',
      },
      {
        title: 'Restart Gitea',
        text: 'Apply the change with `systemctl restart gitea` or `docker restart gitea`, depending on how Gitea is installed.',
      },
      {
        title: 'Send the built-in test email',
        text: 'In the web UI go to **Site Administration → Configuration → Summary → Mailer Configuration** and click **Send test email**; the button sends to your admin email address.',
      },
      {
        title: 'Enable notifications and verify',
        text: 'Optionally set `ENABLE_NOTIFY_MAIL = true` under `[service]` so watchers receive email, then check `http://localhost:5000` or `curl http://localhost:5000/api/messages`.',
      },
    ],
    officialDocs: [
      { label: 'Gitea Email setup', url: 'https://docs.gitea.com/administration/email-setup' },
      { label: 'Gitea Configuration Cheat Sheet (mailer)', url: 'https://docs.gitea.com/administration/config-cheat-sheet' },
    ],
    notes: [
      'In Docker, use `SMTP_ADDR = host.docker.internal` or the smtp4dev Compose service name; the official image also accepts `GITEA__mailer__SMTP_ADDR=host.docker.internal` style environment variables.',
      'Older Gitea releases used a single `HOST = localhost:2525` key instead of `SMTP_ADDR` + `SMTP_PORT`.',
      "If Gitea cannot reach smtp4dev, check the mailer settings UI and Gitea's `mail` log queue.",
    ],
  },
  {
    slug: 'grafana',
    name: 'Grafana',
    short: "Point Grafana's [smtp] section at smtp4dev so alert and test emails are captured locally.",
    metaTitle: 'Test Grafana alert emails with smtp4dev',
    metaDescription: 'Set [smtp] enabled = true and host = localhost:2525 in grafana.ini so Grafana alert and test emails go to smtp4dev with no TLS or login required.',
    intro: "Grafana's `[smtp]` section controls alert notifications, invitations and test email. Point `host` at smtp4dev (host and port go in one setting), enable SMTP, and use an alert contact point's Test button to confirm delivery.",
    snippet: {
      language: 'ini',
      label: 'grafana.ini',
      code: '[smtp]\nenabled = true\nhost = localhost:2525\nfrom_address = grafana@localhost\nfrom_name = Grafana\nstartTLS_policy = NoStartTLS',
    },
    steps: [
      {
        title: 'Edit grafana.ini or set env vars',
        text: 'Edit `grafana.ini` (`/etc/grafana/grafana.ini` for packages, `conf/custom.ini` for standalone/Windows) or set `GF_SMTP_ENABLED=true`, `GF_SMTP_HOST=localhost:2525`, `GF_SMTP_FROM_ADDRESS=grafana@localhost` and `GF_SMTP_STARTTLS_POLICY=NoStartTLS`.',
      },
      {
        title: 'Restart Grafana',
        text: 'Restart the Grafana server so the `[smtp]` section is reloaded. Unlike most settings, `host` takes `hostname:port` (default `localhost:25`); there is no separate port key.',
      },
      {
        title: 'Send a test alert email',
        text: 'Go to **Alerting → Contact points**, create or edit an email contact point, and click **Test**. Enter a recipient address (e.g. `oncall@example.com`) when prompted.',
      },
      {
        title: 'Verify in smtp4dev',
        text: 'Open `http://localhost:5000` or run `curl http://localhost:5000/api/messages` to see the test notification.',
      },
    ],
    officialDocs: [
      { label: 'Grafana configuration: [smtp]', url: 'https://grafana.com/docs/grafana/latest/setup-grafana/configure-grafana/#smtp' },
      { label: 'Configure a Grafana Docker image', url: 'https://grafana.com/docs/grafana/latest/setup-grafana/configure-docker/' },
    ],
    notes: [
      'Leave `user` and `password` empty so Grafana skips SMTP auth; smtp4dev accepts any credentials if you do set them.',
      'If Grafana runs in Docker, use `host.docker.internal:2525` (Docker Desktop) or the smtp4dev Compose service name instead of `localhost:2525`.',
      "`startTLS_policy = NoStartTLS` stops Grafana from trying STARTTLS against smtp4dev's plain listener.",
    ],
  },
  {
    slug: 'uptime-kuma',
    name: 'Uptime Kuma',
    short: 'Create an Uptime Kuma SMTP notification targeting smtp4dev and test monitor alerts locally.',
    metaTitle: 'Test Uptime Kuma email alerts with smtp4dev',
    metaDescription: 'Add an Uptime Kuma SMTP notification for smtp4dev at localhost port 2525 with Security set to None, click Test, and confirm the alert email in smtp4dev.',
    intro: "Uptime Kuma's SMTP notification provider sends monitor up/down alerts and test messages with Nodemailer. Create an SMTP notification pointed at smtp4dev, send its test message, and inspect the captured alert.",
    snippet: {
      language: 'text',
      label: 'Uptime Kuma SMTP notification',
      code: 'Notification Type: SMTP\nHostname: localhost\nPort: 2525\nSecurity: None\nFrom Email: "Uptime Kuma" <kuma@example.com>\nTo Email: you@example.com',
    },
    steps: [
      {
        title: 'Open Notifications',
        text: 'In the Uptime Kuma dashboard open **Notifications** and click **Setup Notification** (or edit an existing notification).',
      },
      {
        title: 'Fill the SMTP settings',
        text: 'Choose Notification Type **SMTP**; set Hostname `localhost`, Port `2525`, Security `None`, From Email and To Email. Tick **Disable STARTTLS** if the form shows it, and leave Username and Password empty.',
      },
      {
        title: 'Send the test notification',
        text: 'Click **Test**. Uptime Kuma sends a test alert and reports success in the toast when smtp4dev accepts it.',
      },
      {
        title: 'Save, attach to a monitor, verify',
        text: 'Save the notification, edit a monitor and select it under Notifications, then check `http://localhost:5000` or `curl http://localhost:5000/api/messages` after the next up/down event.',
      },
    ],
    officialDocs: [
      { label: 'Uptime Kuma docs: Notification Methods', url: 'https://uptime.kuma.pet/docs/Notification-Methods' },
      { label: 'Uptime Kuma SMTP notification form (SMTP.vue)', url: 'https://github.com/louislam/uptime-kuma/blob/master/src/components/notifications/SMTP.vue' },
      { label: 'Uptime Kuma SMTP provider (smtp.js)', url: 'https://github.com/louislam/uptime-kuma/blob/master/server/notification-providers/smtp.js' },
    ],
    notes: [
      'If Uptime Kuma runs in Docker, use `host.docker.internal` or the smtp4dev Compose service name instead of `localhost`.',
      "Security `TLS` means implicit TLS (port 465) and fails against smtp4dev's default TLS-off listener; keep it `None`.",
      'Field labels differ slightly between 1.x and 2.x builds (older forms call Security "SMTP Secure"); the provider fields are `smtpHost`, `smtpPort`, `smtpSecure`, `smtpUsername`, `smtpPassword`, `smtpFrom`, `smtpTo`.',
    ],
  },
  {
    slug: 'zabbix',
    name: 'Zabbix',
    short: 'Configure a Zabbix Email media type (Generic SMTP) to deliver alerts to smtp4dev.',
    metaTitle: 'Test Zabbix email alerts with smtp4dev',
    metaDescription: 'Create a Generic SMTP Email media type in Zabbix for localhost port 2525 with Connection security and Authentication set to None, then send a test alert.',
    intro: "Zabbix sends problem and recovery emails through an Email media type, using either its built-in SMTP client or libcurl. Configure a Generic SMTP media type for smtp4dev, attach it to a user, and test it from the user's media list.",
    snippet: {
      language: 'text',
      label: 'Zabbix Email media type (Generic SMTP)',
      code: 'Email provider: Generic SMTP\nSMTP server: localhost\nSMTP server port: 2525\nSMTP helo: localhost\nEmail: zabbix@example.com\nConnection security: None\nAuthentication: None',
    },
    steps: [
      {
        title: 'Open the Email media type',
        text: 'Go to **Alerts → Media types**, open the pre-defined **Email** media type (or click **Create media type → Email**).',
      },
      {
        title: 'Set Generic SMTP fields',
        text: 'Set **Email provider** to `Generic SMTP`, **SMTP server** `localhost`, **SMTP server port** `2525`, **SMTP helo** `localhost`, **Email** to the From address, **Connection security** `None` and **Authentication** `None`. Click **Update**.',
      },
      {
        title: 'Assign the media to a user and test',
        text: 'Go to **Users → Users**, open a user, click **Media → Add**, choose type **Email**, enter a send-to address, click **Add**, then click **Test** in the media list and choose a test subject/message.',
      },
      {
        title: 'Verify in smtp4dev',
        text: 'Open `http://localhost:5000` or run `curl http://localhost:5000/api/messages`; the test alert should be captured.',
      },
    ],
    officialDocs: [{ label: 'Zabbix documentation: Email media type', url: 'https://www.zabbix.com/documentation/current/en/manual/config/notifications/media/email' }],
    notes: [
      'The Zabbix server (not the browser frontend) opens the SMTP connection, so `localhost` means the Zabbix server host; for a containerized Zabbix server use `host.docker.internal` or the Compose service name.',
      'Do not select Gmail or Office365 as the email provider: those options auto-fill their own SMTP settings.',
      "Alerts are only sent when the Email media type is assigned to a user, the user's media is enabled, and an action operation sends to that user.",
    ],
  },
  {
    slug: 'alertmanager',
    name: 'Prometheus Alertmanager',
    short: 'Send Alertmanager email notifications to smtp4dev via global SMTP settings and an email receiver.',
    metaTitle: 'Test Alertmanager emails with smtp4dev',
    metaDescription: 'Send Prometheus Alertmanager emails to smtp4dev: set global smtp_smarthost to localhost:2525, smtp_require_tls to false, then fire a test alert and verify.',
    intro: 'Alertmanager sends email notifications from global SMTP settings plus per-receiver `email_configs`. Set the smarthost to smtp4dev’s host:port, disable TLS, and send a test alert to confirm routing and delivery.',
    snippet: {
      language: 'yaml',
      label: 'alertmanager.yml',
      code: 'global:\n  smtp_smarthost: localhost:2525\n  smtp_from: alertmanager@example.com\n  smtp_require_tls: false\n\nroute:\n  receiver: local-mail\n\nreceivers:\n  - name: local-mail\n    email_configs:\n      - to: oncall@example.com',
    },
    steps: [
      {
        title: 'Edit alertmanager.yml',
        text: 'Add the `global`, `route` and `receivers` settings above (default file `/etc/alertmanager/alertmanager.yml`). Leave `smtp_auth_username` and `smtp_auth_password` unset for no auth.',
      },
      {
        title: 'Validate and reload',
        text: 'Run `amtool check-config alertmanager.yml`, then reload with `kill -HUP <alertmanager-pid>` or `curl -X POST http://localhost:9093/-/reload` when Alertmanager was started with `--web.enable-lifecycle`.',
      },
      {
        title: 'Fire a test alert',
        text: 'Run `amtool alert add alertname=SMTP4DevTest severity=warning --alertmanager.url=http://localhost:9093`, or use the **New Alert** button in the Alertmanager UI.',
      },
      {
        title: 'Verify in smtp4dev',
        text: "Open `http://localhost:5000` or run `curl http://localhost:5000/api/messages`; the notification should arrive after the route's `group_wait` (default 30s).",
      },
    ],
    officialDocs: [
      { label: 'Alertmanager configuration reference', url: 'https://prometheus.io/docs/alerting/latest/configuration/' },
      { label: 'Alertmanager repository and example configs', url: 'https://github.com/prometheus/alertmanager' },
    ],
    notes: [
      "`smtp_require_tls` defaults to `true`; without `smtp_require_tls: false` Alertmanager requires TLS and cannot deliver to smtp4dev's plain listener.",
      '`smtp_smarthost` must include the port (`localhost:2525`).',
      'If Alertmanager runs in Docker, use `host.docker.internal:2525` or the smtp4dev service name.',
    ],
  },
  {
    slug: 'airflow',
    name: 'Apache Airflow',
    short: "Point Airflow's [smtp] settings at smtp4dev to capture task failure and retry emails.",
    metaTitle: 'Test Airflow email alerts with smtp4dev',
    metaDescription: "Point Airflow's [smtp] settings (or AIRFLOW__SMTP__* env vars) at localhost port 2525, disable STARTTLS and SSL, and capture task failure emails in smtp4dev.",
    intro: "Airflow sends task failure, retry and SLA emails through its email backend. In current Airflow, the SMTP provider emailer reads server settings from the `[smtp]` config section (or `AIRFLOW__SMTP__*` variables) and credentials from an optional `smtp_default` connection, which smtp4dev does not need.",
    snippet: {
      language: 'ini',
      label: 'airflow.cfg',
      code: '[email]\nemail_backend = airflow.providers.smtp.utils.emailer.send_email_smtp\n\n[smtp]\nsmtp_host = localhost\nsmtp_port = 2525\nsmtp_starttls = False\nsmtp_ssl = False\nsmtp_mail_from = airflow@example.com',
    },
    steps: [
      {
        title: 'Add config or env vars',
        text: 'Add the settings to `airflow.cfg`, or export `AIRFLOW__EMAIL__EMAIL_BACKEND=airflow.providers.smtp.utils.emailer.send_email_smtp`, `AIRFLOW__SMTP__SMTP_HOST=localhost`, `AIRFLOW__SMTP__SMTP_PORT=2525`, `AIRFLOW__SMTP__SMTP_STARTTLS=False`, `AIRFLOW__SMTP__SMTP_SSL=False` and `AIRFLOW__SMTP__SMTP_MAIL_FROM=airflow@example.com`.',
      },
      {
        title: 'Restart Airflow components',
        text: 'Restart the scheduler, DAG processor, API server and workers so every component picks up the new configuration.',
      },
      {
        title: 'Trigger an email',
        text: 'Set `email_on_failure=True` on a task that fails (for example `BashOperator(bash_command="exit 1", email_on_failure=True)`) and run the DAG with `airflow dags test`, or send directly with the `EmailOperator` from `apache-airflow-providers-smtp`.',
      },
      {
        title: 'Verify in smtp4dev',
        text: 'Open `http://localhost:5000` or run `curl http://localhost:5000/api/messages` to confirm the failure or test email arrived.',
      },
    ],
    officialDocs: [
      { label: 'Airflow: Email Configuration', url: 'https://airflow.apache.org/docs/apache-airflow/stable/howto/email-config.html' },
      { label: 'SMTP provider: Email backend', url: 'https://airflow.apache.org/docs/apache-airflow-providers-smtp/stable/email-backend.html' },
      { label: 'Airflow configuration reference', url: 'https://airflow.apache.org/docs/apache-airflow/stable/configurations-ref.html' },
    ],
    notes: [
      "`[smtp] smtp_starttls` defaults to `True`; set it to `False` for smtp4dev's default TLS-off listener.",
      'Airflow 3 nuance: with the default `email_backend = airflow.utils.email.send_email_smtp`, SMTP settings are read from the `smtp_default` connection instead. Setting `email_backend = airflow.providers.smtp.utils.emailer.send_email_smtp` (as shown) makes the emailer use `[smtp]` for host/port.',
      'If Airflow runs in Docker, set `smtp_host` to `host.docker.internal` or the smtp4dev Compose service name, on every component that can send email.',
      'No `smtp_default` connection is required: when it is absent, the provider emailer sends without authentication, which smtp4dev accepts.',
    ],
  },
  {
    slug: 'sentry',
    name: 'Sentry (self-hosted)',
    short: "Route self-hosted Sentry's outbound mail to smtp4dev with config.yml mail.* settings.",
    metaTitle: 'Test Sentry emails with smtp4dev',
    metaDescription: 'Route self-hosted Sentry mail to smtp4dev from config.yml: mail.host, mail.port 2525, TLS and SSL off, mail.from set, then re-run ./install.sh and check.',
    intro: 'Self-hosted Sentry sends invite, verification and password-reset email over SMTP configured with `mail.*` keys in `sentry/config.yml`. Replace the built-in `smtp` host with smtp4dev, apply the configuration, and inspect the captured mail.',
    snippet: {
      language: 'yaml',
      label: 'sentry/config.yml',
      code: "mail.backend: 'smtp'\nmail.host: 'host.docker.internal'\nmail.port: 2525\nmail.username: ''\nmail.password: ''\nmail.use-tls: false\nmail.use-ssl: false\nmail.from: 'sentry@example.com'",
    },
    steps: [
      {
        title: 'Edit sentry/config.yml',
        text: "Replace the default `mail.host: 'smtp'` line with the values above. `host.docker.internal` targets smtp4dev running on the Docker host; on a shared Docker network use the smtp4dev service name instead.",
      },
      {
        title: 'Make smtp4dev reachable',
        text: "Publish smtp4dev's SMTP port (`-p 2525:25`) or attach smtp4dev to the same Docker network, and make sure it listens on an address the Sentry containers can reach.",
      },
      {
        title: 'Apply with ./install.sh',
        text: 'From the self-hosted repository root run `./install.sh` to rebuild and restart the containers with the new configuration, and comment out any conflicting `mail.*` values previously saved through the web UI.',
      },
      {
        title: 'Trigger and verify',
        text: 'Send an email such as an organization invite or password reset, then check `http://localhost:5000` or `curl http://localhost:5000/api/messages`.',
      },
    ],
    officialDocs: [
      { label: 'Sentry self-hosted email configuration', url: 'https://develop.sentry.dev/self-hosted/configuration/email/' },
      { label: 'Sentry email settings reference (mail.*)', url: 'https://develop.sentry.dev/backend/application-domains/email/' },
    ],
    notes: [
      "Sentry's default built-in `smtp` container is bypassed once `mail.host` points at smtp4dev; re-running `./install.sh` is required after editing config.yml.",
      "Sentry's sample config notes that `mail.use-tls` and `mail.use-ssl` are mutually exclusive; keep both false for smtp4dev's TLS-off default.",
      'If `mail.from` seems ignored, check `SENTRY_SERVER_EMAIL` and `SENTRY_MAIL_HOST` in `.env`/`sentry.conf.py`, which set `mail.from` and `mail.list-namespace` in the self-hosted defaults.',
    ],
  },
];

