const express = require('express');
const Order = require('../models/Order');
const Product = require('../models/Product');
const { requireRole } = require('../middleware/auth');
const { sendEmail } = require('../utils/email');

const router = express.Router();

router.get('/', async (req, res, next) => {
  try {
    const { page = 1, limit = 10, status } = req.query;
    const orders = await Order.findByUser(req.user.id, { page: Number(page), limit: Number(limit), status });
    const total = await Order.countDocuments({ user: req.user.id });
    res.json({ orders, total, page: Number(page) });
  } catch (err) { next(err); }
});

router.get('/:id', async (req, res, next) => {
  try {
    const order = await Order.findById(req.params.id)
      .populate('items.product', 'name images price');
    if (!order) return res.status(404).json({ error: 'Order not found' });
    if (order.user.toString() !== req.user.id && req.user.role !== 'admin') {
      return res.status(403).json({ error: 'Not authorized' });
    }
    res.json(order);
  } catch (err) { next(err); }
});

router.post('/', async (req, res, next) => {
  try {
    const { items, shippingAddress, paymentMethod } = req.body;

    if (!items || !items.length) {
      return res.status(400).json({ error: 'Order must have at least one item' });
    }

    const orderItems = [];
    for (const item of items) {
      const product = await Product.findById(item.productId);
      if (!product) return res.status(400).json({ error: `Product ${item.productId} not found` });
      if (!product.isInStock()) return res.status(400).json({ error: `${product.name} is out of stock` });
      if (product.stock < item.quantity) {
        return res.status(400).json({ error: `Insufficient stock for ${product.name}` });
      }

      await product.decrementStock(item.quantity);
      orderItems.push({
        product: product._id,
        name: product.name,
        price: product.price,
        quantity: item.quantity,
      });
    }

    const order = new Order({
      user: req.user.id,
      items: orderItems,
      shippingAddress: shippingAddress || req.user.getDefaultAddress(),
      payment: { method: paymentMethod || 'credit_card' },
      shippingCost: 9.99,
    });
    order.calculateTotals();
    await order.save();

    await sendEmail(req.user.email, 'Order Confirmation', `Your order #${order._id} has been placed.`);

    res.status(201).json(order);
  } catch (err) { next(err); }
});

router.put('/:id/status', requireRole('admin'), async (req, res, next) => {
  try {
    const { status, trackingNumber } = req.body;
    const order = await Order.findById(req.params.id);
    if (!order) return res.status(404).json({ error: 'Order not found' });

    if (trackingNumber) order.trackingNumber = trackingNumber;
    await order.transitionTo(status);

    if (status === 'shipped') {
      const user = await require('../models/User').findById(order.user);
      await sendEmail(user.email, 'Order Shipped', `Your order #${order._id} is on its way! Tracking: ${trackingNumber}`);
    }

    res.json(order);
  } catch (err) { next(err); }
});

router.post('/:id/cancel', async (req, res, next) => {
  try {
    const order = await Order.findById(req.params.id);
    if (!order) return res.status(404).json({ error: 'Order not found' });
    if (order.user.toString() !== req.user.id) {
      return res.status(403).json({ error: 'Not authorized' });
    }
    await order.transitionTo('cancelled');
    res.json({ message: 'Order cancelled', order });
  } catch (err) { next(err); }
});

router.get('/stats', requireRole('admin'), async (req, res, next) => {
  try {
    const { startDate, endDate } = req.query;
    const stats = await Order.getStats(
      new Date(startDate || Date.now() - 30 * 24 * 60 * 60 * 1000),
      new Date(endDate || Date.now())
    );
    res.json(stats[0] || { totalOrders: 0, totalRevenue: 0, avgOrderValue: 0 });
  } catch (err) { next(err); }
});

module.exports = router;
