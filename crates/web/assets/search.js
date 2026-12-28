// Makes the search field more comfortable. Everything also works without this file.
// It stores nothing and only talks to the server that the page came from.
"use strict";
(() => {
  const field = document.getElementById("q");
  if (!field) return;
  const form = field.form;
  let list = null, items = [], chosen = -1, typed = field.value, last = 0, timer = 0;

  const close = () => {
    list?.remove();
    list = null; items = []; chosen = -1;
    field.setAttribute("aria-expanded", "false");
    field.removeAttribute("aria-activedescendant");
  };

  const choose = (n) => {
    items[chosen]?.setAttribute("aria-selected", "false");
    chosen = n;
    const item = items[n];
    item?.setAttribute("aria-selected", "true");
    field.value = item ? item.textContent : typed;
    if (item) field.setAttribute("aria-activedescendant", item.id);
    else field.removeAttribute("aria-activedescendant");
  };

  const show = (texts) => {
    close();
    if (!texts.length || document.activeElement !== field) return;
    list = document.createElement("ul");
    list.className = "suggestions";
    list.id = "suggestions";
    list.setAttribute("role", "listbox");
    list.setAttribute("aria-label", "Suggestions");
    items = texts.map((text, n) => {
      const item = document.createElement("li");
      item.id = "suggestion-" + n;
      item.setAttribute("role", "option");
      item.setAttribute("aria-selected", "false");
      item.textContent = text;
      // Before the field loses its focus, which would close the list.
      item.addEventListener("mousedown", (e) => {
        e.preventDefault();
        field.value = text;
        form.requestSubmit();
      });
      list.append(item);
      return item;
    });
    form.append(list);
    field.setAttribute("aria-expanded", "true");
  };

  const ask = async () => {
    const mine = ++last;
    if (typed.trim().length < 2 || typed.startsWith("!")) return close();
    try {
      const answer = await fetch("/suggest?q=" + encodeURIComponent(typed), { credentials: "omit" });
      const texts = answer.ok ? (await answer.json())[1] : [];
      if (mine === last) show(texts.filter((t) => t !== typed.trim().toLowerCase()));
    } catch { close(); }
  };

  const clear = document.createElement("button");
  clear.type = "button";
  clear.className = "clear";
  clear.setAttribute("aria-label", "Clear");
  clear.textContent = "\u00d7";
  clear.hidden = !field.value;
  clear.addEventListener("click", () => {
    field.value = typed = "";
    clear.hidden = true;
    last++;
    close();
    field.focus();
  });
  field.after(clear);

  field.setAttribute("role", "combobox");
  field.setAttribute("aria-autocomplete", "list");
  field.setAttribute("aria-controls", "suggestions");
  field.setAttribute("aria-expanded", "false");
  field.addEventListener("input", () => {
    typed = field.value;
    clear.hidden = !typed;
    clearTimeout(timer);
    timer = setTimeout(ask, 90);
  });
  field.addEventListener("blur", () => { last++; close(); });
  field.addEventListener("keydown", (e) => {
    if (e.isComposing || !list) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const step = e.key === "ArrowDown" ? 1 : -1;
      // One place more than there are items: the text that was typed.
      choose(((chosen + 1 + step + items.length + 1) % (items.length + 1)) - 1);
    } else if (e.key === "Escape") {
      e.preventDefault();
      field.value = typed;
      close();
    }
  });
  form.addEventListener("submit", () => { last++; clearTimeout(timer); close(); });

  document.addEventListener("keydown", (e) => {
    if (e.key !== "/" || e.ctrlKey || e.metaKey || e.altKey || /^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName)) return;
    e.preventDefault();
    field.focus();
    field.select();
  });

  // An open filter closes when something else is used.
  const shut = (except) => {
    for (const menu of document.querySelectorAll("details.menu[open]")) if (menu !== except) menu.open = false;
  };
  document.addEventListener("click", (e) => shut(e.target.closest("details.menu")));
  document.addEventListener("focusin", (e) => shut(e.target.closest("details.menu")));
  document.addEventListener("keydown", (e) => {
    const menu = e.key === "Escape" && document.querySelector("details.menu[open]");
    if (!menu) return;
    menu.open = false;
    menu.querySelector("summary").focus();
  });
})();
