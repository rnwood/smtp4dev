using System;
using System.ComponentModel;
using System.Globalization;
using System.Linq;

namespace Rnwood.Smtp4dev.Server.Settings
{
    [TypeConverter(typeof(UserFromStringConverter))]
    public record UserOptions
    {
        public string Username { get; set; }
        public string Password { get; set; }

        public string DefaultMailbox { get; set; } = "Default";

        /// <summary>
        /// Admins can access every mailbox, the sessions, the server log and the settings.
        /// When no user is marked as admin, the users of the default mailbox are the admins.
        /// </summary>
        public bool IsAdmin { get; set; }
    }

    public class UserFromStringConverter : TypeConverter
    {
        public override bool CanConvertFrom(ITypeDescriptorContext context, Type sourceType)
        {
            return sourceType == typeof(string);
        }

        public override object ConvertFrom(ITypeDescriptorContext context, CultureInfo culture, object value)
        {
            string stringValue =  value as string;

            string[] values = stringValue.Split('=', 2);

            if (values.Length != 2) {
                throw new FormatException("User must be in format \"Username=Password\"");
            }

            return new UserOptions { Username = values[0], Password = values[1] };
        }
    }
}
