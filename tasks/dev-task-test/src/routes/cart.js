const express = require('express');
const Product = require('../models/Product');

const router = express.Router();

// In-memory cart storage (production should use Redis or DB)
const carts = new Map();

function getCart(userId) {
  if (!carts.has(userId)) {
    carts.set(userId, { items: [], updatedAt: new Date() });
  }
  return carts.get(userId);
}

// GET /api/cart
router.get('/', (req, res) => {
  const cart = getCart(req.user.id);
  const total = cart.items.reduce((sum, item) => sum + item.price * item.quantity, 0);
  res.json({ items: cart.items, total, itemCount: cart.items.length });
});

// POST /api/cart/items - Add item
router.post('/items', async (req, res, next) => {
  try {
    const { productId, quantity = 1 } = req.body;
    const product = await Product.findById(productId);
    if (!product) return res.status(404).json({ error: 'Product not found' });
    if (!product.isInStock()) return res.status(400).json({ error: 'Product out of stock' });

    const cart = getCart(req.user.id);
    const existingItem = cart.items.find(i => i.productId === productId);

    if (existingItem) {
      existingItem.quantity += quantity;
    } else {
      cart.items.push({
        productId,
        name: product.name,
        price: product.price,
        quantity,
        image: product.images?.[0]?.url || null,
      });
    }
    cart.updatedAt = new Date();

    const total = cart.items.reduce((sum, item) => sum + item.price * item.quantity, 0);
    res.json({ items: cart.items, total });
  } catch (err) { next(err); }
});

// PUT /api/cart/items/:productId - Update quantity
router.put('/items/:productId', (req, res) => {
  const { quantity } = req.body;
  const cart = getCart(req.user.id);
  const item = cart.items.find(i => i.productId === req.params.productId);
  if (!item) return res.status(404).json({ error: 'Item not in cart' });

  if (quantity <= 0) {
    cart.items = cart.items.filter(i => i.productId !== req.params.productId);
  } else {
    item.quantity = quantity;
  }
  cart.updatedAt = new Date();

  const total = cart.items.reduce((sum, i) => sum + i.price * i.quantity, 0);
  res.json({ items: cart.items, total });
});

// DELETE /api/cart/items/:productId
router.delete('/items/:productId', (req, res) => {
  const cart = getCart(req.user.id);
  cart.items = cart.items.filter(i => i.productId !== req.params.productId);
  cart.updatedAt = new Date();
  res.json({ items: cart.items });
});

// DELETE /api/cart - Clear cart
router.delete('/', (req, res) => {
  carts.delete(req.user.id);
  res.json({ items: [], total: 0 });
});

module.exports = router;
