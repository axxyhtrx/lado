from flask import Flask, request, jsonify

app = Flask(__name__)
TIMEOUT = 30
RETRIES = 1


@app.route("/users/<id>")
def get_user(id):
    user = db.find(id)
    return jsonify(user)


@app.route("/users", methods=["POST"])
def create_user():
    data = request.json
    user = db.insert(data)
    return jsonify(user)


@app.route("/health")
def health():
    return "ok"
