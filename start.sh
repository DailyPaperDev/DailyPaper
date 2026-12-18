#!/usr/bin/env bash
set -euo pipefail
umask 077

project_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
configured_data_dir=""
if [[ -z "${DAILYPAPER_DATA_DIR:-}" && -f "$project_dir/runtime/paths.json" ]]; then
  configured_data_dir="$(node -e 'try{const d=require(process.argv[1]);process.stdout.write(typeof d.dataDir==="string"?d.dataDir:"")}catch(e){}' "$project_dir/runtime/paths.json" 2>/dev/null || true)"
fi
data_dir="${DAILYPAPER_DATA_DIR:-${configured_data_dir:-$project_dir/runtime}}"
backend_port="${DAILYPAPER_PORT:-8765}"
frontend_port="${VITE_PORT:-5173}"
backend_url="http://127.0.0.1:${backend_port}"
frontend_url="http://127.0.0.1:${frontend_port}"

command -v uv >/dev/null 2>&1 || { echo "uv is required. Install uv and run: uv sync" >&2; exit 1; }
command -v npm >/dev/null 2>&1 || { echo "Node.js and npm are required." >&2; exit 1; }
command -v curl >/dev/null 2>&1 || { echo "curl is required to verify local services." >&2; exit 1; }

mkdir -p -- "$data_dir"
data_dir="$(cd -- "$data_dir" && pwd)"
if [[ "$(uname -s)" == "Linux" ]]; then
  chmod 700 "$data_dir"
fi
log_dir="$data_dir/logs"
export DAILYPAPER_DATA_DIR="$data_dir"
export VITE_API_PROXY_TARGET="$backend_url"
mkdir -p "$log_dir"

port_is_listening() {
  if command -v ss >/dev/null 2>&1; then
    ss -ltn "sport = :$1" 2>/dev/null | grep -q LISTEN
  else
    return 1
  fi
}

wait_for_url() {
  local url="$1"
  local attempts="$2"
  for ((i = 0; i < attempts; i++)); do
    if curl --silent --show-error --fail --max-time 1 "$url" >/dev/null 2>&1; then
      return 0
    fi
    sleep 0.25
  done
  return 1
}

if ! curl --silent --show-error --fail --max-time 1 "$backend_url/api/health" >/dev/null 2>&1; then
  if port_is_listening "$backend_port"; then
    echo "Port $backend_port is occupied by a service that is not a healthy DailyPaper API." >&2
    exit 1
  fi
  uv sync --locked --project "$project_dir" --quiet
  nohup uv run --project "$project_dir" dailypaper serve --port "$backend_port" \
    >"$log_dir/backend.out.log" 2>"$log_dir/backend.err.log" </dev/null &
  echo "$!" >"$data_dir/backend.pid"
  if ! wait_for_url "$backend_url/api/health" 400; then
    echo "DailyPaper backend failed to start. See $log_dir/backend.err.log." >&2
    exit 1
  fi
fi

if ! curl --silent --show-error --fail --max-time 1 "$frontend_url/" >/dev/null 2>&1; then
  if port_is_listening "$frontend_port"; then
    echo "Port $frontend_port is occupied by a service that is not a healthy frontend." >&2
    exit 1
  fi
  if [[ ! -d "$project_dir/frontend/node_modules" ]]; then
    npm --prefix "$project_dir/frontend" install
  fi
  nohup npm --prefix "$project_dir/frontend" run dev -- \
    --host 127.0.0.1 --port "$frontend_port" \
    >"$log_dir/frontend.out.log" 2>"$log_dir/frontend.err.log" </dev/null &
  echo "$!" >"$data_dir/frontend.pid"
  if ! wait_for_url "$frontend_url/" 200; then
    echo "DailyPaper frontend failed to start. See $log_dir/frontend.err.log." >&2
    exit 1
  fi
fi

echo "DailyPaper is running: $frontend_url"
echo "Backend API: $backend_url"
echo "Data directory: $data_dir"
if [[ "${DAILYPAPER_NO_BROWSER:-0}" != "1" ]] && command -v xdg-open >/dev/null 2>&1; then
  xdg-open "$frontend_url" >/dev/null 2>&1 || true
fi
