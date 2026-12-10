// Только для Chrome. Нативная программа делает то же самое без JS.
document.querySelectorAll('[data-action]').forEach(b => b.addEventListener('click', () => {
  const [op, id] = b.dataset.action.split(':');
  const el = document.getElementById(id);
  if (op === 'inc') el.textContent = String(+el.textContent + 1);
  if (op === 'toggle') el.classList.toggle('hidden');
}));
