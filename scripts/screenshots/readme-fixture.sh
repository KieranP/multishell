#!/bin/bash
# Fills <folder>/home with what README.md's pictures show: acme-api, webapp and
# infra, their worktrees, and the stand-ins for the services and the agents.
set -euo pipefail

if [ $# -ne 1 ]; then
    echo "usage: $0 <folder>" >&2
    exit 64
fi

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
fixture="$(cd "$1" && pwd -P)"
home="$fixture/home"
work="$home/Work"
if [ -e "$home" ]; then
    echo "$home is there already; refusing to write over it" >&2
    exit 1
fi
mkdir -p "$work"
# The shell expands it at each prompt.
# shellcheck disable=SC2016
shell_prompt='\n\[\e[1;34m\]\w\[\e[0m\] [\[\e[1;35m\]$(git branch --show-current)\[\e[0m\]]\n> '
. "$here/scratch-home.sh"

repository() {
    git init --quiet "$work/$1"
    git -C "$work/$1" remote add origin "https://github.com/acme/$1.git"
}

commit_all() {
    git -C "$1" add -A
    commit_at "$@"
}

worktree() {
    local project=$1 branch=$2
    git -C "$work/$project" worktree add --quiet -b "$branch" \
        "$work/$project-worktrees/${branch//\//-}" main
}

api="$work/acme-api"
repository acme-api
write "$api/README.md" <<'EOF'
# acme-api

The Acme orders API.
EOF
write "$api/src/middleware/auth.js" <<'EOF'
export function requireUser(req, res, next) {
  next()
}
EOF
write "$api/src/middleware/rate-limit.js" <<'EOF'
const WINDOW_MS = 60_000
export function rateLimit(req, res, next) {
  next()
}
EOF
write "$api/src/routes/orders.js" <<'EOF'
export function listOrders(req, res) {
  res.json([])
}
EOF
write "$api/test/orders.test.js" <<'EOF'
import test from "node:test"
import assert from "node:assert"
import { listOrders } from "../src/routes/orders.js"

test("a user with no orders gets an empty list", () => {
  listOrders({ user: {} }, { json: (orders) => assert.deepEqual(orders, []) })
})
EOF
commit_all "$api" "2024-03-04T10:00:00Z" "Start the orders API"
track "$api" main
worktree acme-api feat/auth
worktree acme-api fix/rate-limit

auth="$api-worktrees/feat-auth"
write "$auth/src/middleware/auth.js" <<'EOF'
export function requireUser(req, res, next) {
  const token = req.headers.authorization
  if (!token) return res.status(401).end()
  req.user = verify(token)
  next()
}
EOF
commit_all "$auth" "2024-04-02T10:00:00Z" "Reject requests without a valid token"
track "$api" feat/auth
write "$auth/src/middleware/token.js" <<'EOF'
export function verify(token) {
  return { id: token.slice(7) }
}
EOF
write "$auth/src/routes/orders.js" <<'EOF'
import { requireUser } from "../middleware/auth.js"

export function listOrders(req, res) {
  res.json(req.user.orders ?? [])
}
EOF
write "$auth/test/token.test.js" <<'EOF'
import test from "node:test"
import assert from "node:assert"
import { verify } from "../src/middleware/token.js"

test("verify rejects a token without a signature", () => {
  assert.equal(verify("Bearer 42"), null)
})
EOF
printf '\nAuth: send a bearer token.\n' >> "$auth/README.md"

limit="$api-worktrees/fix-rate-limit"
echo 'export const requestsPerMinute = 100' >> "$limit/src/middleware/rate-limit.js"
commit_all "$limit" "2024-04-05T10:00:00Z" "Limit each token to 100 requests a minute"
track "$api" fix/rate-limit
write "$limit/src/middleware/rate-limit.js" <<'EOF'
const WINDOW_MS = 60_000
export const requestsPerMinute = 100

const hits = new Map()

function recentHits(key, now) {
  const kept = (hits.get(key) ?? []).filter((at) => now - at < WINDOW_MS)
  hits.set(key, kept)
  return kept
}

export function rateLimit(req, res, next) {
  const key = req.user?.id ?? req.ip
  const now = Date.now()
  const recent = recentHits(key, now)
  if (recent.length >= requestsPerMinute) {
    const retryAfter = Math.ceil((recent[0] + WINDOW_MS - now) / 1000)
    res.set("Retry-After", String(retryAfter))
    return res.status(429).json({ error: "Too many requests" })
  }
  recent.push(now)
  res.set("X-RateLimit-Remaining", String(requestsPerMinute - recent.length))
  next()
}
EOF

webapp="$work/webapp"
repository webapp
write "$webapp/package.json" <<'EOF'
{
  "name": "acme-webapp",
  "private": true,
  "scripts": { "dev": "vite", "build": "vite build" }
}
EOF
write "$webapp/src/dashboard.js" <<'EOF'
export function render(orders) {
  return orders.map((order) => `<li>${order.name}</li>`).join("")
}
EOF
commit_all "$webapp" "2024-02-12T10:00:00Z" "Start the web app"
worktree webapp chore/deps
worktree webapp feat/dashboard
deps="$webapp-worktrees/chore-deps"
write "$deps/package.json" <<'EOF'
{
  "name": "acme-webapp",
  "private": true,
  "scripts": { "dev": "vite", "build": "vite build" },
  "devDependencies": { "vite": "^7.1.0" }
}
EOF
commit_all "$deps" "2024-04-03T10:00:00Z" "Move to Vite 7"
git -C "$webapp" merge --quiet --ff-only chore/deps
track "$webapp" chore/deps
track "$webapp" main
dashboard="$webapp-worktrees/feat-dashboard"
write "$dashboard/src/totals.js" <<'EOF'
export const total = (orders) => orders.reduce((sum, order) => sum + order.price, 0)
EOF
commit_all "$dashboard" "2024-04-04T10:00:00Z" "Add up the dashboard's orders"
track "$webapp" feat/dashboard
cat >> "$dashboard/src/dashboard.js" <<'EOF'

export const count = (orders) => orders.length
export const isEmpty = (orders) => orders.length === 0
EOF

infra="$work/infra"
repository infra
write "$infra/cdn/main.tf" <<'EOF'
resource "acme_cdn" "site" {
  origin = "webapp.acme.example"
}
EOF
commit_all "$infra" "2024-01-22T10:00:00Z" "Describe the CDN"
track "$infra" main
worktree infra ops/cdn

# Draws the lines of the file it is given, and again when the pane changes size.
# The app's own state reports say which agent it stands in for.
write "$home/bin/agent-screen" <<'EOF'
#!/bin/bash
title=$1
screen=${2:-}
printf '\033]2;%s\007\033[?25l' "$title"
drawn=
while size=$(stty size 2> /dev/null); do
    if [ "$size" != "$drawn" ]; then
        rule=$(printf '%*s' "${size#* }" '' | sed 's/ /─/g')
        printf '\033[3J\033[H\033[2J'
        if [ -n "$screen" ]; then printf '%s' "$(sed "s/{rule}/$rule/" "$screen")"; fi
        drawn=$size
    fi
    sleep 0.5
done
EOF
chmod +x "$home/bin/agent-screen"

# {B} is bold, {C} code, {D} dim, {G} green, {R} red, {Y} yellow, {0} plain.
screen() {
    local escape=$'\033'
    sed -e "s/{B}/${escape}[1m/g" -e "s/{C}/${escape}[94m/g" -e "s/{D}/${escape}[2m/g" \
        -e "s/{G}/${escape}[32m/g" -e "s/{R}/${escape}[31m/g" -e "s/{Y}/${escape}[33m/g" \
        -e "s/{0}/${escape}[0m/g" | write "$home/screens/$1"
}

screen request-authentication <<'EOF'
{G}●{0} I read both files. Authentication does not work yet, for
  five reasons:

  1. {C}verify{0} {B}is never imported.{0} {C}requireUser{0} calls it, but
     {C}auth.js{0} has no import from {C}token.js{0}. I found
     this by reading the code and didn't run the server; the
     call should throw a ReferenceError and return a 500.
  2. {B}Nothing is actually checked.{0} {C}verify{0} has no signature
     check, so the header {C}Bearer 1{0} makes the caller user 1.
     Anyone can pick any user ID.
  3. {B}The scheme is never checked.{0} {C}Basic dXNlcjpwYXNz{0} turns
     into the ID {C}XNlcjpwYXNz{0}, and a header shorter than 7
     characters turns into {C}{ id: "" }{0}. Both get through.
  4. {B}{C}requireUser{0}{B} ignores a failed verify.{0} Even once {C}verify{0}
     returns {C}null{0} for bad tokens, {C}requireUser{0} still sets
     {C}req.user = null{0} and calls {C}next(){0}. It needs to return
     401 when {C}verify{0} gives back nothing.
  5. {B}{C}test/token.test.js{0}{B} fails.{0} I ran it: it expects
     {C}verify("Bearer 42"){0} to return {C}null{0}, but it returns
     {C}{ id: '42' }{0}. That is problem 2 showing up in the test.

  Both {C}token.js{0} and its test are untracked files on this
  branch, so none of this has been committed yet.

{D}✻ Cogitated for 21s{0}

{D}{rule}{0}
❯
{D}{rule}{0}

  {Y}⏵⏵ auto mode on{0} {D}(shift+tab to cycle){0}
EOF

screen signature-checking <<'EOF'
❯ How would you add signature checking in src/middleware/token.js?
  Don't edit anything yet.

{G}●{0} I'll read the middleware, its test and what calls it first.

{G}●{0} {B}Bash{0}(git status --short)
  {D}⎿{0}   M README.md
      M src/routes/orders.js
     ?? src/middleware/token.js
     ?? test/token.test.js

{G}●{0} {B}Bash{0}(git diff src/routes/orders.js)
  {D}⎿{0}  src/routes/orders.js | 4 +++-
      1 file changed, 3 insertions(+), 1 deletion(-)
     {D}… +11 lines{0}

{G}●{0} {B}Bash{0}(ls -a)
  {D}⎿{0}  src/
     test/
     .git
     README.md

  {D}Read{0} {B}1{0} {D}file, listed{0} {B}1{0} {D}directory{0}

● Four steps. I didn't edit anything.

  - {B}Token format and secret.{0} A token becomes {C}Bearer <id>.<sig>{0}, where
    {C}sig{0} is the base64url HMAC-SHA256 of {C}id{0}, made with {C}node:crypto{0}
    and a key from {C}process.env.TOKEN_SECRET{0}. If that variable is
    unset, {C}verify{0} throws rather than accepting unsigned tokens.
  - {B}{C}verify{0}{B} in {C}src/middleware/token.js{0}{B}.{0} It requires the {C}Bearer{0}
    prefix, splits on the last {C}.{0}, and recomputes the HMAC. It
    compares the two with {C}crypto.timingSafeEqual{0}, checking lengths
    first because that function throws when they differ. It returns {C}{{0}
    {C}id }{0} on a match and {C}null{0} for anything malformed or mismatched.
    Today it returns {C}{ id: token.slice(7) }{0} for any input.
  - {B}Caller in {C}src/middleware/auth.js{0}{B}.{0} {C}requireUser{0} calls {C}verify{0} but
    never imports it, so every request with a token currently throws
    a ReferenceError. The fix is to add the import and return 401
    when {C}verify{0} returns {C}null{0}, instead of setting {C}req.user = null{0} and
    calling {C}next(){0}.
  - {B}Tests in {C}test/token.test.js{0}{B}.{0} The existing "rejects a token
    without a signature" test should fail against the current code,
    and I'd run it before changing anything. Then I'd add cases for a
    validly signed token, a tampered id, a signature of the wrong
    length and a missing {C}Bearer{0} prefix, and run {C}node --test test/{0}.
    There is no {C}package.json{0}, so there is no npm test script to use.

{D}✻ Sautéed for 19s{0}

{D}{rule}{0}
❯
{D}{rule}{0}

  {Y}⏵⏵ auto mode on{0} {D}(shift+tab to cycle){0}
EOF

python3 -I - "$fixture/services.json" "$work" <<'EOF'
import datetime
import json
import subprocess
import sys

destination, work = sys.argv[1:]


def head(project, branch):
    command = ["git", "-C", f"{work}/{project}", "rev-parse", branch]
    return subprocess.run(command, check=True, capture_output=True, text=True).stdout.strip()


def minutes_ago(minutes):
    now = datetime.datetime.now(datetime.timezone.utc)
    return (now - datetime.timedelta(minutes=minutes)).strftime("%Y-%m-%dT%H:%M:%SZ")


def pull_request(number, project, branch, title, **rest):
    return {
        "number": number, "title": title, "state": "open", "baseBranch": "main",
        "headBranch": branch, "headCommit": head(project, branch),
        "headRepository": f"acme/{project}", "updatedAt": minutes_ago(20), **rest,
    }


def check(name, status="passed", required=True, **rest):
    return {"name": name, "workflow": "build-and-test", "status": status,
            "isRequired": required, **rest}


def thread(number, line, body):
    return {"id": f"T{number}", "path": "src/middleware/rate-limit.js", "line": line,
            "diffHunk": "@@ -1,5 +1,24 @@",
            "comments": [{"id": f"C{number}", "author": "maria-k", "body": body}]}


def run(project, branch, subject, status, jobs, failures=()):
    return {
        "id": f"{project}-{branch}", "branch": branch, "commit": head(project, branch),
        "subject": subject, "status": status, "createdAt": minutes_ago(15),
        "repository": f"acme/{project}", "failures": list(failures),
        "workflows": [{"name": "build-and-test", "status": status, "jobs": [
            {"id": f"{project}-{branch}-{name}", "name": name, "status": job_status}
            for name, job_status in jobs]}],
    }


test_log = """FAIL test/rate-limit.test.js
  × allows 100 requests a minute (41 ms)

    Expected: 200
    Received: 429

      at Object.<anonymous> (test/rate-limit.test.js:18:24)

Tests: 1 failed, 11 passed, 12 total"""
all_passed = [("build", "passed"), ("test", "passed"), ("lint", "passed")]
limit_title = "Limit each token to 100 requests a minute"
auth_title = "Reject requests without a valid token"
stand_in = {
    "pullRequests": [
        pull_request(
            42, "acme-api", "feat/auth", auth_title, review="approved", isReadyToMerge=True,
            checks=[check("build"), check("test"), check("lint"), check("typecheck"),
                    check("audit", required=False)]),
        pull_request(
            44, "acme-api", "fix/rate-limit", limit_title, review="changes-requested",
            blocker="blocked",
            checks=[check("build"), check("test", "failed", log=test_log),
                    check("lint", required=False)],
            threads=[
                thread(1, 3, "This Map grows with every token ever seen. "
                             "Can we drop a key once its window is empty?"),
                thread(2, 18, "Return Retry-After with the 429 so clients know when to try again."),
            ]),
        pull_request(
            17, "webapp", "feat/dashboard", "Add up the dashboard's orders",
            review="changes-requested", blocker="blocked", checks=[check("build", "running")]),
    ],
    "ciRuns": [
        run("acme-api", "main", "Start the orders API", "passed", all_passed),
        run("acme-api", "feat/auth", auth_title, "passed", all_passed),
        run("acme-api", "fix/rate-limit", limit_title, "failed",
            [("build", "passed"), ("test", "failed"), ("lint", "passed")],
            [{"workflow": "build-and-test", "job": "test", "text": test_log}]),
        run("webapp", "chore/deps", "Move to Vite 7", "passed", all_passed),
        run("webapp", "feat/dashboard", "Add up the dashboard's orders", "running",
            [("build", "running")]),
    ],
}
with open(destination, "w", encoding="utf-8") as out:
    json.dump(stand_in, out, indent=2)
EOF
printf '%s\n' "$api" "$webapp" "$infra" > "$fixture/projects.txt"
