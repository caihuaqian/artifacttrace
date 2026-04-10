const sendEmail = async (to, subject, body) => {
  // Stub implementation — in production, use nodemailer or SendGrid
  console.log(`[Email] To: ${to}, Subject: ${subject}`);
  return { success: true, messageId: `msg_${Date.now()}` };
};

const sendOrderConfirmation = async (user, order) => {
  const itemList = order.items.map(i => `- ${i.name} x${i.quantity}: $${(i.price * i.quantity).toFixed(2)}`).join('\n');
  const body = `Hi ${user.name},\n\nYour order #${order._id} has been confirmed.\n\n${itemList}\n\nTotal: $${order.total.toFixed(2)}\n\nThank you for shopping with us!`;
  return sendEmail(user.email, `Order Confirmation #${order._id}`, body);
};

const sendShippingNotification = async (user, order) => {
  return sendEmail(user.email, `Order Shipped #${order._id}`,
    `Your order has been shipped! Tracking: ${order.trackingNumber || 'N/A'}`);
};

module.exports = { sendEmail, sendOrderConfirmation, sendShippingNotification };
