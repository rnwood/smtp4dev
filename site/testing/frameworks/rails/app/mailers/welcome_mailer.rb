class WelcomeMailer < ActionMailer::Base
  default from: "dev@example.com"

  def welcome(to, name)
    mail(
      to: to,
      subject: "Welcome aboard",
      body: "Hello #{name}, your account is ready.",
    )
  end
end
