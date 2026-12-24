# OAuth2/XOAUTH2 Authentication

Validate OAuth2/XOAUTH2 bearer tokens from an OpenID Connect identity provider for SMTP authentication. For SMTP auth mechanisms and security guidance, see [Security and Authentication](Security-and-Authentication.md#smtp-authentication).

smtp4dev supports OAuth2/XOAUTH2 authentication for SMTP connections, allowing you to validate access tokens against an Identity Provider (IDP) such as Azure AD, Google, Okta, or any OpenID Connect compatible provider.

## How OAuth2 Authentication Works

When a client connects using XOAUTH2 authentication:

1. **With `SmtpAllowAnyCredentials=true`**: Any OAuth2 token is accepted without validation (default behavior, suitable for development)
2. **With `SmtpAllowAnyCredentials=false`** and OAuth2Authority configured:
   - The access token is validated against the configured IDP
   - Token signature, expiration, issuer, and audience are verified
   - The subject claim from the token must match the provided username (case-insensitive)
   - The username must exist in the configured Users list
   - Authentication fails if validation fails, the subject doesn't match, or the user is not configured

## Configuration

To enable OAuth2 token validation, configure the following settings:

### OAuth2Authority (Required for validation)

The OpenID Connect authority URL for your IDP. This URL should point to the base URL where the OpenID Connect discovery document can be found.

**Examples:**
- Azure AD (multi-tenant): `https://login.microsoftonline.com/common/v2.0`
- Azure AD (single tenant): `https://login.microsoftonline.com/{tenant-id}/v2.0`
- Google: `https://accounts.google.com`
- Okta: `https://{your-domain}.okta.com/oauth2/default`

**Command Line**: `--oauth2authority="https://login.microsoftonline.com/common/v2.0"`

**Configuration File**:
```json
{
  "ServerOptions": {
    "OAuth2Authority": "https://login.microsoftonline.com/common/v2.0"
  }
}
```

**Environment Variable**: `ServerOptions__OAuth2Authority`

### OAuth2Audience (Optional but recommended)

The expected audience value for tokens. If specified, tokens must be issued for this audience.

**Command Line**: `--oauth2audience="your-app-id"`

**Configuration File**:
```json
{
  "ServerOptions": {
    "OAuth2Audience": "api://your-application-id"
  }
}
```

**Environment Variable**: `ServerOptions__OAuth2Audience`

### OAuth2Issuer (Optional)

The expected issuer value for tokens. If not specified, the issuer is validated using the authority's discovery document.

**Command Line**: `--oauth2issuer="https://login.microsoftonline.com/{tenant-id}/v2.0"`

**Configuration File**:
```json
{
  "ServerOptions": {
    "OAuth2Issuer": "https://login.microsoftonline.com/{tenant-id}/v2.0"
  }
}
```

**Environment Variable**: `ServerOptions__OAuth2Issuer`

### Users (Required when SmtpAllowAnyCredentials=false)

When OAuth2 authentication is used with `SmtpAllowAnyCredentials=false`, you must configure the allowed users. The username in the Users list must match the subject claim from the OAuth2 token (case-insensitive).

**Command Line**: `--user="john@example.com=password"`

Note: The CLI `--user` option uses `username=password` format, so supply a placeholder password there. The password is not used for OAuth2 token validation and can be any value in JSON configuration.

**Configuration File**:
```json
{
  "ServerOptions": {
    "Users": [
      {
        "Username": "john@example.com",
        "Password": "not-used-for-oauth2"
      },
      {
        "Username": "jane@example.com",
        "Password": "not-used-for-oauth2"
      }
    ]
  }
}
```

**Environment Variable**: `ServerOptions__Users__0__Username`, `ServerOptions__Users__0__Password`

## Complete Example

**Azure AD Configuration:**
```json
{
  "ServerOptions": {
    "AuthenticationRequired": true,
    "SmtpAllowAnyCredentials": false,
    "OAuth2Authority": "https://login.microsoftonline.com/common/v2.0",
    "OAuth2Audience": "api://your-application-id",
    "SmtpEnabledAuthTypesWhenNotSecureConnection": "XOAUTH2",
    "SmtpEnabledAuthTypesWhenSecureConnection": "XOAUTH2",
    "Users": [
      {
        "Username": "john@example.com",
        "Password": "not-used-for-oauth2"
      }
    ]
  }
}
```

**Google OAuth2 Configuration:**
```json
{
  "ServerOptions": {
    "AuthenticationRequired": true,
    "SmtpAllowAnyCredentials": false,
    "OAuth2Authority": "https://accounts.google.com",
    "OAuth2Audience": "your-google-client-id.apps.googleusercontent.com",
    "Users": [
      {
        "Username": "john@example.com",
        "Password": "not-used-for-oauth2"
      }
    ]
  }
}
```

## Subject Claim Mapping

The token validator checks these claims in order and uses the first non-empty value:
1. `preferred_username` - Preferred username
2. `email` - Email address
3. `upn` - User Principal Name
4. `sub` - Subject identifier
5. `ClaimTypes.NameIdentifier` - .NET name identifier claim

The value from the first found claim must match the username provided in the XOAUTH2 authentication data (case-insensitive).

## Troubleshooting

**Authentication fails with "OAuth2Authority not configured":**
- Ensure `OAuth2Authority` is set when `SmtpAllowAnyCredentials` is false
- Verify the authority URL is correct and accessible

**Authentication fails with "Token validation error":**
- Check that the token hasn't expired
- Verify the token was issued by the configured authority
- Ensure the audience claim matches `OAuth2Audience` if configured
- Check server logs for detailed error messages

**Authentication fails with "subject mismatch":**
- The subject claim in the token must match the username provided in the XOAUTH2 authentication
- Both values are compared case-insensitively
- Check which claim is being used (preferred_username, email, upn, sub, or NameIdentifier)

**Authentication fails with "username not in configured users list":**
- When `SmtpAllowAnyCredentials=false`, the username must be in the configured Users list
- Add the user to the Users configuration with any password (password is not used for OAuth2)
- Ensure the username matches the subject claim from the token (case-insensitive)

## Development vs Production

**Development Mode** (default):
```json
{
  "ServerOptions": {
    "SmtpAllowAnyCredentials": true
  }
}
```
- Any credentials are accepted
- OAuth2 tokens are not validated
- Suitable for local development and testing

**Production Mode**:
```json
{
  "ServerOptions": {
    "AuthenticationRequired": true,
    "SmtpAllowAnyCredentials": false,
    "OAuth2Authority": "https://your-idp.com",
    "OAuth2Audience": "your-app-id",
    "Users": [
      {
        "Username": "allowed-user@example.com",
        "Password": "not-used-for-oauth2"
      }
    ]
  }
}
```
- Credentials are validated
- OAuth2 tokens are validated against the IDP
- Subject must match username
- Username must be in configured Users list

## Working Example

See the [OAuth2/XOAUTH2 with JHipster Registry example](../examples/oauth2-jhipster/) for a complete working demonstration of OAuth2 authentication using Docker.
