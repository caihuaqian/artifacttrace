const express = require('express');
const Product = require('../models/Product');
const { requireRole } = require('../middleware/auth');
const { validateProduct } = require('../utils/validators');

const router = express.Router();

// GET /api/products - List products
router.get('/', async (req, res, next) => {
  try {
    const { category, search, page = 1, limit = 20, sort = '-createdAt', minPrice, maxPrice } = req.query;

    let query = { isActive: true };
    if (category) query.category = category;
    if (minPrice || maxPrice) {
      query.price = {};
      if (minPrice) query.price.$gte = Number(minPrice);
      if (maxPrice) query.price.$lte = Number(maxPrice);
    }

    let products;
    if (search) {
      products = await Product.search(search, { page: Number(page), limit: Number(limit) });
    } else {
      products = await Product.find(query)
        .sort(sort)
        .skip((Number(page) - 1) * Number(limit))
        .limit(Number(limit))
        .populate('seller', 'name');
    }

    const total = await Product.countDocuments(query);
    res.json({ products, total, page: Number(page), pages: Math.ceil(total / Number(limit)) });
  } catch (err) { next(err); }
});

// GET /api/products/:id
router.get('/:id', async (req, res, next) => {
  try {
    const product = await Product.findById(req.params.id).populate('seller', 'name email');
    if (!product) return res.status(404).json({ error: 'Product not found' });
    res.json(product);
  } catch (err) { next(err); }
});

// POST /api/products - Create (seller/admin only)
router.post('/', requireRole('seller', 'admin'), async (req, res, next) => {
  try {
    const errors = validateProduct(req.body);
    if (errors.length) return res.status(400).json({ errors });

    const product = new Product({ ...req.body, seller: req.user.id });
    await product.save();
    res.status(201).json(product);
  } catch (err) { next(err); }
});

// PUT /api/products/:id - Update (owner/admin only)
router.put('/:id', async (req, res, next) => {
  try {
    const product = await Product.findById(req.params.id);
    if (!product) return res.status(404).json({ error: 'Product not found' });
    if (product.seller.toString() !== req.user.id && req.user.role !== 'admin') {
      return res.status(403).json({ error: 'Not authorized' });
    }
    Object.assign(product, req.body);
    await product.save();
    res.json(product);
  } catch (err) { next(err); }
});

// DELETE /api/products/:id - Soft delete
router.delete('/:id', async (req, res, next) => {
  try {
    const product = await Product.findById(req.params.id);
    if (!product) return res.status(404).json({ error: 'Product not found' });
    if (product.seller.toString() !== req.user.id && req.user.role !== 'admin') {
      return res.status(403).json({ error: 'Not authorized' });
    }
    product.isActive = false;
    await product.save();
    res.json({ message: 'Product deactivated' });
  } catch (err) { next(err); }
});

// POST /api/products/:id/rate
router.post('/:id/rate', async (req, res, next) => {
  try {
    const { score } = req.body;
    if (!score || score < 1 || score > 5) {
      return res.status(400).json({ error: 'Score must be between 1 and 5' });
    }
    const product = await Product.findById(req.params.id);
    if (!product) return res.status(404).json({ error: 'Product not found' });
    await product.addRating(score);
    res.json({ rating: product.rating });
  } catch (err) { next(err); }
});

module.exports = router;
