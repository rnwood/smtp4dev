Rails.application.routes.draw do
  post "/welcome", to: "welcome#create"
end
