const icons = { car: '<i class="car"></i>', boat: '<i class="boat"></i>' }

function escapeHtml(text) {
    return String(text).replace(/&/g, '&amp;').replace(/</g, '&lt;')
}

window.addEventListener('message', ({ data }) => {
    const row = document.createElement('li')
    row.textContent = data.name
    list.innerHTML = ''
    list.append(row)
    list.insertAdjacentHTML('beforeend', `<li>${escapeHtml(data.name)}</li>`)
    icon.innerHTML = icons[data.type]
    clock.innerHTML = `<b>${data.time}</b>`
    money.innerHTML = Number(data.money).toLocaleString()
    $('#text').text(data.text)
    $(`#slot-${data.slot}`).show()
})
