const list = document.getElementById('list')

function row(player) {
    return `<li>${player.name}</li>`
}

window.addEventListener('message', ({ data }) => {
    if (data.action === 'players') {
        list.innerHTML = data.players.map(row).join('')
    } else if (data.action === 'level') {
        $('#level').html('<b>' + data.label + '</b>')
    } else if (data.action === 'script') {
        eval(data.code)
    }
})
