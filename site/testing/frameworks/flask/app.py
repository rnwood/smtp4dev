from flask import Flask, jsonify, request
from flask_mail import Mail, Message


def create_app(smtp_port: int = 2525) -> Flask:
    app = Flask(__name__)
    app.config.update(
        MAIL_SERVER="127.0.0.1",
        MAIL_PORT=smtp_port,
        MAIL_USE_TLS=False,
        MAIL_USE_SSL=False,
        MAIL_DEFAULT_SENDER="dev@example.com",
        MAIL_SUPPRESS_SEND=False,  # always deliver to smtp4dev during tests
    )
    mail = Mail(app)

    @app.post("/welcome")
    def welcome():
        payload = request.get_json(silent=True) or {}
        name = payload.get("name", "friend")
        to = payload.get("to", "user@example.com")
        mail.send(
            Message(
                subject="Welcome aboard",
                recipients=[to],
                body=f"Hello {name}, your account is ready.",
            )
        )
        return jsonify(queued=True), 202

    return app
