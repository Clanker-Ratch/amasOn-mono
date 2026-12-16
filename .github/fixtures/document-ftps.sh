#!/bin/sh
set -eu

apt-get update -qq
apt-get install -y -qq openssl
pip install --quiet pyftpdlib==2.1.0 pyopenssl==25.3.0
mkdir -p /srv/documents
openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj '/CN=Document test CA' \
    -addext 'basicConstraints=critical,CA:TRUE' -keyout /tmp/ca.key -out /trust/ca.pem
openssl req -new -newkey rsa:2048 -nodes -subj '/CN=localhost' \
    -keyout /tmp/server.key -out /tmp/server.csr
printf '%s\n' 'subjectAltName=DNS:localhost' 'extendedKeyUsage=serverAuth' > /tmp/server.ext
openssl x509 -req -in /tmp/server.csr -CA /trust/ca.pem -CAkey /tmp/ca.key \
    -CAserial /tmp/ca.serial -CAcreateserial -days 1 -extfile /tmp/server.ext -out /tmp/server.pem

exec python - <<'PY'
from pyftpdlib.authorizers import DummyAuthorizer
from pyftpdlib.handlers import TLS_FTPHandler
from pyftpdlib.servers import FTPServer

authorizer = DummyAuthorizer()
authorizer.add_user("fixture", "fixture_only", "/srv/documents", perm="elradfmwMT")
TLS_FTPHandler.authorizer = authorizer
TLS_FTPHandler.certfile = "/tmp/server.pem"
TLS_FTPHandler.keyfile = "/tmp/server.key"
TLS_FTPHandler.tls_control_required = True
TLS_FTPHandler.tls_data_required = True
FTPServer(("127.0.0.1", 2121), TLS_FTPHandler).serve_forever()
PY
