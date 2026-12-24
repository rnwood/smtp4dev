import json

from django.core.mail import EmailMessage
from django.http import JsonResponse
from django.views.decorators.csrf import csrf_exempt
from django.views.decorators.http import require_POST


@csrf_exempt
@require_POST
def welcome(request):
    payload = json.loads(request.body or b"{}")
    name = payload.get("name", "friend")
    to = payload.get("to", "user@example.com")

    EmailMessage(
        subject="Welcome aboard",
        body=f"Hello {name}, your account is ready.",
        from_email="dev@example.com",
        to=[to],
    ).send()

    return JsonResponse({"queued": True}, status=202)
