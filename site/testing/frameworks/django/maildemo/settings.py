from pathlib import Path

BASE_DIR = Path(__file__).resolve().parent.parent
SECRET_KEY = "test-only-secret-key"
DEBUG = False
ALLOWED_HOSTS = ["*"]

INSTALLED_APPS = []
MIDDLEWARE = ["django.middleware.common.CommonMiddleware"]
ROOT_URLCONF = "maildemo.urls"
TEMPLATES = []
WSGI_APPLICATION = "maildemo.wsgi.application"
DEFAULT_AUTO_FIELD = "django.db.models.BigAutoField"

def smtp_mailers(port: int = 2525) -> dict:
    """Django 6.1+ MAILERS config that sends through smtp4dev (no TLS)."""
    return {
        "default": {
            "BACKEND": "django.core.mail.backends.smtp.EmailBackend",
            "OPTIONS": {
                "host": "127.0.0.1",
                "port": port,
                "use_tls": False,
                "use_ssl": False,
            },
        }
    }


MAILERS = smtp_mailers(2525)
