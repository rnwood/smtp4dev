class WelcomeController < ActionController::API
  def create
    payload = params.permit(:name, :to).to_h
    to = payload["to"].presence || "user@example.com"
    name = payload["name"].presence || "friend"

    WelcomeMailer.welcome(to, name).deliver_now

    render json: { queued: true }, status: :accepted
  end
end
