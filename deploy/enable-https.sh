#!/usr/bin/env bash
# Finish the NEKOSTATUS HTTPS setup once DNS for the domain points here.
#   1. obtain a Let's Encrypt cert (webroot, same as the other sites)
#   2. install the HTTPS nginx config, test, reload (never restart)
#   3. make NEKOSTATUS listen on localhost only and trust nginx's headers
set -euo pipefail
DOMAIN=${1:-status.catsuki.cc}
EMAIL=${2:-}
IP=$(curl -s -4 -m 10 https://api.ipify.org || true)
SITE=/etc/nginx/sites-available/$DOMAIN
CFG=/etc/nekostatus/nekostatus.toml

resolved=$(getent ahostsv4 "$DOMAIN" | awk '{print $1; exit}' || true)
if [[ -z "$resolved" ]]; then
  echo "DNS: $DOMAIN does not resolve yet — add an A record → ${IP:-this server}" >&2
  exit 1
fi
if [[ -n "$IP" && "$resolved" != "$IP" ]]; then
  echo "note: $DOMAIN resolves to $resolved, this server is $IP (Cloudflare proxy?) — continuing"
fi

mail_args=(--register-unsafely-without-email)
[[ -n "$EMAIL" ]] && mail_args=(-m "$EMAIL")
if [[ ! -f /etc/letsencrypt/live/$DOMAIN/fullchain.pem ]]; then
  certbot certonly --webroot -w /var/www/letsencrypt -d "$DOMAIN" --non-interactive --agree-tos "${mail_args[@]}"
fi

cp "$SITE" "$SITE.bak.$(date +%s)" 2>/dev/null || true
install -m 644 /root/nekostatus-nginx-https.conf "$SITE"
ln -sf "$SITE" "/etc/nginx/sites-enabled/$DOMAIN"
if ! nginx -t; then
  echo "nginx config test failed — restoring previous site config" >&2
  latest=$(ls -t "$SITE".bak.* 2>/dev/null | head -1)
  [[ -n "$latest" ]] && cp "$latest" "$SITE"
  exit 1
fi
systemctl reload nginx

sed -i 's/^listen = .*/listen = "127.0.0.1:9787"/; s/^trust_proxy = .*/trust_proxy = true/' "$CFG"
systemctl restart nekostatus
sleep 2
curl -fsS "https://$DOMAIN/healthz" && echo "  ← https://$DOMAIN is live"
