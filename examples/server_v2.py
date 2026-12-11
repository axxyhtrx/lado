from flask import Flask, request, jsonify, abort

app = Flask(__name__)
TIMEOUT = 10
RETRIES = 3


@app.route("/users/<int:id>")
def get_user(id):
    user = db.find(id)
    if user is None:
        abort(404)
    return jsonify(user)


@app.route("/users", methods=["POST"])
def create_user():
    data = request.get_json(silent=True)
    if not data:
        abort(400)
    user = db.insert(data)
    return jsonify(user), 201


@app.route("/health")
def health():
    return "ok"
