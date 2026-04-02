// Global State
let currentRole = 'participant';

document.addEventListener('DOMContentLoaded', () => {
    document.querySelectorAll('.role-btn').forEach(btn => {
        btn.addEventListener('click', (e) => {
            document.querySelectorAll('.role-btn').forEach(b => b.classList.remove('active'));
            let target = e.currentTarget;
            target.classList.add('active');
            currentRole = target.dataset.role;
        });
    });

    document.getElementById('login-form').addEventListener('submit', (e) => {
        e.preventDefault();
        login();
    });

    document.getElementById('mobile-toggle').addEventListener('click', () => {
        document.getElementById('sidebar').classList.toggle('show');
    });

    document.querySelectorAll('.nav-links li').forEach(li => {
        li.addEventListener('click', () => {
            if(window.innerWidth <= 768) {
                document.getElementById('sidebar').classList.remove('show');
            }
        });
    });

    initChart();
});

function login() {
    document.getElementById('view-login').classList.remove('active');
    setTimeout(() => {
        document.getElementById('view-login').classList.add('hidden');
        document.getElementById('app-layout').classList.remove('hidden');
        
        applyRolePermissions();
        navigate('dashboard');
        notify(`Welcome to Ignite Workspace.`);
    }, 300);
}

function logout() {
    document.getElementById('app-layout').classList.add('hidden');
    document.getElementById('view-login').classList.remove('hidden');
    setTimeout(() => {
        document.getElementById('view-login').classList.add('active');
        notify('Signed out safely.');
    }, 50);
}

function applyRolePermissions() {
    const adminElements = document.querySelectorAll('.admin-only');
    adminElements.forEach(el => el.style.display = '');

    if (currentRole === 'participant') {
        adminElements.forEach(el => el.style.display = 'none');
    } else if (currentRole === 'coordinator') {
        document.querySelectorAll('[onclick="navigate(\'scrutiny\')"]').forEach(el => el.style.display = 'none');
    }
}

function navigate(viewId) {
    document.querySelectorAll('.view').forEach(view => view.classList.remove('active'));
    document.querySelectorAll('.nav-links li').forEach(li => li.classList.remove('active'));

    document.getElementById(`view-${viewId}`).classList.add('active');
    
    const activeNav = document.querySelector(`.nav-links li[onclick="navigate('${viewId}')"]`);
    if(activeNav) activeNav.classList.add('active');

    const title = activeNav ? activeNav.innerText.trim() : viewId;
    document.getElementById('page-title').innerText = title;

    if (viewId === 'dashboard') if(attendanceChart) attendanceChart.update();
}

function notify(message) {
    const container = document.getElementById('notification-container');
    const notif = document.createElement('div');
    notif.className = `notification`;
    notif.innerHTML = `<span>${message}</span>`;
    container.appendChild(notif);

    setTimeout(() => {
        notif.classList.add('fade-out');
        setTimeout(() => notif.remove(), 300);
    }, 3000);
}

let attendanceChart;
function initChart() {
    const ctx = document.getElementById('attendanceChart').getContext('2d');
    
    attendanceChart = new Chart(ctx, {
        type: 'line',
        data: {
            labels: ['Mon', 'Tue', 'Wed', 'Thu', 'Fri'],
            datasets: [{
                label: 'Interactivity',
                data: [450, 600, 850, 1100, 1420],
                borderColor: '#2997ff',
                backgroundColor: 'rgba(41, 151, 255, 0.1)',
                borderWidth: 2,
                tension: 0.4,
                fill: true,
                pointBackgroundColor: '#fff',
                pointBorderColor: '#2997ff',
                pointRadius: 4
            }]
        },
        options: {
            responsive: true,
            maintainAspectRatio: false,
            plugins: { legend: { display: false } },
            scales: {
                y: { display: false },
                x: {
                    grid: { display: false },
                    ticks: { color: '#86868b' }
                }
            }
        }
    });
}

function loadScrutinyDetails(id) {
    document.querySelectorAll('.scrutiny-item').forEach(item => {
        item.style.borderColor = 'var(--border-subtle)';
        item.style.background = 'rgba(255,255,255,0.03)';
    });
    event.currentTarget.style.borderColor = 'var(--accent)';
    event.currentTarget.style.background = 'rgba(41, 151, 255, 0.1)';
    
    document.getElementById('scrutiny-details').innerHTML = `
        <h3>Inspect: ${id}</h3>
        <div class="flex-center mt-1" style="background: rgba(0,0,0,0.5); padding: 2rem; border-radius:12px;">
            <i class="fa-solid fa-file-pdf fa-3x" style="color:#ff3b30"></i>
            <p class="mt-1">Verification_Doc_${id}.pdf</p>
        </div>
        <div class="input-group mt-1">
            <label>Auditor Notes</label>
            <textarea class="input-glass" rows="2" placeholder="..."></textarea>
        </div>
        <div class="flex-gap mt-1">
            <button class="btn btn-success flex-1" onclick="notify('Authorized ${id}')">Authorize</button>
            <button class="btn btn-danger flex-1" onclick="notify('Rejected ${id}')">Reject</button>
        </div>
    `;
}

function updateCert() {
    const name = document.getElementById('cert-name').value;
    const cat = document.getElementById('cert-category').value;
    document.getElementById('cert-name-text').innerText = name || 'Name';
    document.getElementById('cert-type-text').innerText = cat.toUpperCase();
}

function simulateScan() {
    notify('Scanning FaceID / QR...', 'primary');
    setTimeout(() => {
        const id = 'IGN-' + Math.floor(Math.random() * 900 + 100);
        appendLog(id);
        notify(`Verified ${id}`, 'success');
    }, 1000);
}

function manualAttendance(input) {
    if(input.value.trim() !== '') {
        appendLog(input.value.trim());
        notify(`Verified ${input.value}`, 'success');
        input.value = '';
    }
}

function appendLog(id) {
    const logContainer = document.getElementById('attendance-log');
    const newLog = document.createElement('div');
    newLog.style = "padding: 0.8rem; background: rgba(52, 199, 89, 0.1); border-radius: 10px; color: var(--success); font-size: 0.9rem;";
    newLog.innerHTML = `<i class="fa-solid fa-check"></i> ${id.toUpperCase()} Check-in registered`;
    logContainer.insertBefore(newLog, logContainer.firstChild);
}
