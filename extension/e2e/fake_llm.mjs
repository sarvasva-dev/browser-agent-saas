// Fake OpenAI-compatible LLM that "reads" the TOON page and fills the demo form.
import http from 'node:http';
const leaks = [];
let calls = 0;
function rows(prompt) {
  const out = [];
  for (const line of prompt.split('\n')) {
    const m = line.match(/^  (e\d+),([^,]*),(.*)$/);
    if (m) out.push({ ref: m[1], role: m[2], rest: m[3], line });
  }
  return out;
}
function decide(p) {
  if (p.includes('Registration successful')) return { action: 'done', summary: 'Registration ho gaya ✓' };
  const r = rows(p);
  const by = (name) => r.find((x) => x.rest.startsWith(name + ','));
  const val = (x) => x.rest.split(',')[1] || '';
  const name = by('Full name'), email = by('Email'), country = by('Country'), terms = by('I agree to the terms'), reg = by('Register');
  if (name && !val(name)) return { action: 'type', ref: name.ref, text: 'Sarvasva', status: 'Naam bhar raha hai' };
  if (email && !val(email)) return { action: 'type', ref: email.ref, text: 'sarvasva@example.com', status: 'Email bhar raha hai' };
  if (country && !val(country).includes('India')) return { action: 'select', ref: country.ref, value: 'India' };
  if (terms && !terms.line.includes('checked')) return { action: 'click', ref: terms.ref };
  if (reg) return { action: 'click', ref: reg.ref, sensitive: 'SUBMIT', status: 'Submit kar raha hai' };
  return { action: 'fail', summary: 'form not found' };
}
http.createServer((req, res) => {
  let b = '';
  req.on('data', (c) => (b += c));
  req.on('end', () => {
    calls++;
    const body = JSON.parse(b || '{}');
    const prompt = JSON.stringify(body.messages || []);
    if (prompt.includes('hunter2secret')) leaks.push(calls);
    if (req.url === '/stats') { res.end(JSON.stringify({ calls, leaks })); return; }
    const user = body.messages?.at(-1)?.content || '';
    const d = decide(typeof user === 'string' ? user : '');
    res.setHeader('content-type', 'application/json');
    res.end(JSON.stringify({ choices: [{ message: { content: JSON.stringify(d) } }], usage: { total_tokens: 50 } }));
  });
}).listen(9911, '127.0.0.1', () => console.log('fake llm on 9911'));
