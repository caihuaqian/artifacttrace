const express = require('express');
const jwt = require('jsonwebtoken');
const User = require('../models/User');
const { validateRegister, validateLogin } = require('../utils/validators');

const router = express.Router();

// POST /api/users/register
router.post('/register', async (req, res, next) => {
  try {
    const errors = validateRegister(req.body);
    if (errors.length) return res.status(400).json({ errors });

    const existing = await User.findOne({ email: req.body.email.toLowerCase() });
    if (existing) return res.status(409).json({ error: 'Email already registered' });

    const user = new User(req.body);
    await user.save();

    const token = jwt.sign({ id: user._id, role: user.role }, process.env.JWT_SECRET, { expiresIn: '7d' });
    res.status(201).json({ user: user.toPublicJSON(), token });
  } catch (err) { next(err); }
});

// POST /api/users/login
router.post('/login', async (req, res, next) => {
  try {
    const errors = validateLogin(req.body);
    if (errors.length) return res.status(400).json({ errors });

    const user = await User.findByEmail(req.body.email);
    if (!user || !(await user.comparePassword(req.body.password))) {
      return res.status(401).json({ error: 'Invalid email or password' });
    }

    if (!user.isActive) return res.status(403).json({ error: 'Account is deactivated' });

    user.lastLogin = new Date();
    await user.save();

    const token = jwt.sign({ id: user._id, role: user.role }, process.env.JWT_SECRET, { expiresIn: '7d' });
    res.json({ user: user.toPublicJSON(), token });
  } catch (err) { next(err); }
});

// GET /api/users/me - Get current user profile
router.get('/me', require('../middleware/auth').authMiddleware, async (req, res, next) => {
  try {
    const user = await User.findById(req.user.id).populate('wishlist', 'name price images');
    if (!user) return res.status(404).json({ error: 'User not found' });
    res.json(user.toPublicJSON());
  } catch (err) { next(err); }
});

// PUT /api/users/me - Update profile
router.put('/me', require('../middleware/auth').authMiddleware, async (req, res, next) => {
  try {
    const allowedFields = ['name', 'phone', 'avatar', 'preferences'];
    const updates = {};
    for (const field of allowedFields) {
      if (req.body[field] !== undefined) updates[field] = req.body[field];
    }
    const user = await User.findByIdAndUpdate(req.user.id, updates, { new: true });
    res.json(user.toPublicJSON());
  } catch (err) { next(err); }
});

// POST /api/users/me/addresses
router.post('/me/addresses', require('../middleware/auth').authMiddleware, async (req, res, next) => {
  try {
    const user = await User.findById(req.user.id);
    const address = await user.addAddress(req.body);
    res.status(201).json(address);
  } catch (err) { next(err); }
});

// POST /api/users/me/wishlist/:productId
router.post('/me/wishlist/:productId', require('../middleware/auth').authMiddleware, async (req, res, next) => {
  try {
    const user = await User.findById(req.user.id);
    if (!user.wishlist.includes(req.params.productId)) {
      user.wishlist.push(req.params.productId);
      await user.save();
    }
    res.json({ wishlist: user.wishlist });
  } catch (err) { next(err); }
});

module.exports = router;
