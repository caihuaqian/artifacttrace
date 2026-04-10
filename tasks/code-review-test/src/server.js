const express = require('express');
const { UserService } = require('./user_service');
const { AuthMiddleware } = require('./auth');
const { Database } = require('./database');
const { Logger } = require('./logger');

const app = express();
app.use(express.json());

const db = new Database();
const userService = new UserService(db);
const logger = new Logger();

// Auth middleware
app.use('/api', AuthMiddleware.verify);

// ============================================================
// User CRUD endpoints
// ============================================================

app.post('/api/users', async (req, res) => {
  try {
    const { username, email, password, role } = req.body;
    const user = await userService.createUser(username, email, password, role);
    logger.info(`User created: ${username}`);
    res.status(201).json(user);
  } catch (err) {
    logger.error(`Create user failed: ${err.message}`);
    res.status(500).json({ error: err.message });
  }
});

app.get('/api/users', async (req, res) => {
  const page = parseInt(req.query.page) || 1;
  const limit = parseInt(req.query.limit) || 50;
  const users = await userService.listUsers(page, limit);
  res.json(users);
});

app.get('/api/users/:id', async (req, res) => {
  const user = await userService.getUserById(req.params.id);
  if (!user) {
    return res.status(404).json({ error: 'User not found' });
  }
  res.json(user);
});

app.put('/api/users/:id', async (req, res) => {
  const updates = req.body;
  const user = await userService.updateUser(req.params.id, updates);
  res.json(user);
});

app.delete('/api/users/:id', async (req, res) => {
  await userService.deleteUser(req.params.id);
  res.status(204).send();
});

// ============================================================
// Search & bulk operations
// ============================================================

app.get('/api/users/search', async (req, res) => {
  const query = req.query.q;
  const results = await db.query(
    `SELECT * FROM users WHERE username LIKE '%${query}%' OR email LIKE '%${query}%'`
  );
  res.json(results);
});

app.post('/api/users/bulk-import', async (req, res) => {
  const users = req.body.users;
  const results = [];
  for (const userData of users) {
    try {
      const user = await userService.createUser(
        userData.username, userData.email, userData.password, userData.role
      );
      results.push({ success: true, user });
    } catch (err) {
      results.push({ success: false, error: err.message });
    }
  }
  res.json({ imported: results.filter(r => r.success).length, results });
});

app.post('/api/users/:id/change-password', async (req, res) => {
  const { oldPassword, newPassword } = req.body;
  const user = await userService.getUserById(req.params.id);
  if (user.password === oldPassword) {
    await userService.updateUser(req.params.id, { password: newPassword });
    res.json({ success: true });
  } else {
    res.status(403).json({ error: 'Wrong password' });
  }
});

// ============================================================
// Admin endpoints
// ============================================================

app.get('/api/admin/stats', async (req, res) => {
  const totalUsers = await db.query('SELECT COUNT(*) as count FROM users');
  const activeUsers = await db.query(
    "SELECT COUNT(*) as count FROM users WHERE last_login > datetime('now', '-30 days')"
  );
  const roleDistribution = await db.query(
    'SELECT role, COUNT(*) as count FROM users GROUP BY role'
  );
  res.json({
    total: totalUsers[0].count,
    active: activeUsers[0].count,
    roles: roleDistribution,
  });
});

app.post('/api/admin/reset-user/:id', async (req, res) => {
  await userService.updateUser(req.params.id, {
    password: 'default123',
    locked: false,
    loginAttempts: 0,
  });
  logger.info(`Admin reset user ${req.params.id}`);
  res.json({ success: true });
});

// Start server
const PORT = process.env.PORT || 3000;
app.listen(PORT, () => {
  logger.info(`Server started on port ${PORT}`);
});

module.exports = app;
