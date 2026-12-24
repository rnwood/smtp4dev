using System;
using System.ComponentModel;
using System.Diagnostics.CodeAnalysis;
using System.Dynamic;
using System.Net;
using System.Net.Security;
using System.Security.Authentication;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;
using Esprima.Ast;

namespace Rnwood.Smtp4dev.Server.Settings
{
    public record ServerOptions
    {
        private string database = "database.db";

        public string Urls { get; set; }

        public int Port { get; set; } = 25;
        public bool AllowRemoteConnections { get; set; } = true;
        public string BindAddress { get; set; }

        public string Database { get => database?.Trim('"'); set => database = value; }
        public int NumberOfMessagesToKeep { get; set; } = 100;
        public int NumberOfSessionsToKeep { get; set; } = 100;

        public string BasePath { get; set; } = "/";

        public TlsMode TlsMode { get; set; } = TlsMode.None;

        public TlsMode Pop3TlsMode { get; set; } = TlsMode.None;

        [AllowNull]
        public string SslProtocols { get; set; } = null;

        public string TlsCipherSuites { get; set; } = "";

        public string TlsCertificateStoreThumbprint { get; set; }
        public string TlsCertificate { get; set; }
        public string TlsCertificatePrivateKey { get; set; }

        public string TlsCertificatePassword { get; set; } = "";

        public string HostName { get; set; } = Dns.GetHostName();

        public int? ImapPort { get; set; } = 143;
        public int? Pop3Port { get; set; } = 110;

        public bool RecreateDb { get; set; }

        public bool LockSettings { get; set; } = false;

        public bool DisableMessageSanitisation { get; set; } = false;
        public string CredentialsValidationExpression { get; set; }
        public bool AuthenticationRequired { get; set; } = false;
        public bool SecureConnectionRequired { get; set; } = false;

        public bool SmtpAllowAnyCredentials { get; set; }
        public string RecipientValidationExpression { get; set; }

        public string MessageValidationExpression { get; set; }

        public string CommandValidationExpression { get; set; }
        public bool DisableIPv6 { get; set; } = false;

        public UserOptions[] Users { get; set; } = [];

        public bool WebAuthenticationRequired { get; set; } = false;
        
        /// <summary>
        /// DEPRECATED: Use mailbox configuration with AuthenticatedUsers property instead for better flexibility.
        /// When true, authenticated SMTP sessions will deliver messages to the user's DefaultMailbox, 
        /// bypassing all mailbox routing rules including header filters.
        /// For more flexible routing that allows header-based filtering even for authenticated users,
        /// configure mailboxes with the AuthenticatedUsers property and position them in the desired order.
        /// </summary>
        [Obsolete("Use mailbox configuration with AuthenticatedUsers property instead for better flexibility")]
        public bool DeliverMessagesToUsersDefaultMailbox { get; set; } = true;

#pragma warning disable CS0618
        internal bool GetDeliverMessagesToUsersDefaultMailbox() => DeliverMessagesToUsersDefaultMailbox;
#pragma warning restore CS0618

        public string SmtpEnabledAuthTypesWhenNotSecureConnection { get; set; } = "PLAIN,LOGIN,CRAM-MD5";

        public string SmtpEnabledAuthTypesWhenSecureConnection { get; set; } = "PLAIN,LOGIN,CRAM-MD5";

        public MailboxOptions[] Mailboxes { get; set; } = [];

        public string HtmlValidateConfig { get; set; }

        public bool DisableHtmlValidation { get; set; } = false;

        public bool DisableHtmlCompatibilityCheck { get; set; } = false;

        /// <summary>
        /// When true, messages are scored on receipt by the bundled Rspamd WebAssembly runtime
        /// (hosted in-process with Wasmtime) and the score/rules are shown in the web UI.
        /// If the runtime is unavailable, messages are still accepted and left unscored.
        /// </summary>
        public bool SpamScoringEnabled { get; set; } = true;

        /// <summary>
        /// Optional path to a custom Rspamd config file or directory of config overrides.
        /// A file replaces the bundled rspamd.conf; a directory is overlaid onto the bundled
        /// Rspamd config directory (local.d, override.d, maps.d, etc.). Requires restart.
        /// </summary>
        public string SpamScoringConfigPath { get; set; } = "";

        public long? MaxMessageSize { get; set; }
        
        public bool ValidateBareLineFeed { get; set; } = false;

        public bool Pop3SecureConnectionRequired { get; set; } = false;

        public string DeliverToStdout { get; set; } = "";

        public int? ExitAfterMessages { get; set; }

        /// <summary>
        /// OAuth2/XOAUTH2 Identity Provider (IDP) Authority URL for token validation.
        /// Example: https://login.microsoftonline.com/common/v2.0 for Azure AD
        /// When SmtpAllowAnyCredentials is false, tokens will be validated against this IDP.
        /// </summary>
        public string OAuth2Authority { get; set; }

        /// <summary>
        /// OAuth2/XOAUTH2 Audience value for token validation.
        /// The token must be issued for this audience to be accepted.
        /// </summary>
        public string OAuth2Audience { get; set; }

        /// <summary>
        /// OAuth2/XOAUTH2 Issuer value for token validation.
        /// The token must be issued by this issuer to be accepted.
        /// If not specified, issuer validation is performed using the authority's discovery document.
        /// </summary>
        public string OAuth2Issuer { get; set; }
    }

}
