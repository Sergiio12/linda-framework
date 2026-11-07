/** JSON contracts. Monetary values are integer cents; dates are Madrid calendar dates. */
export interface Entity {
  id: number;
}
export interface Settings {
  name: string;
  phone: string;
  email: string;
  address: string;
}
export interface Customer extends Entity {
  name: string;
  phone: string;
  email: string;
  notes: string;
}
export interface Vehicle extends Entity {
  customer_id: number;
  make: string;
  model: string;
  plate: string;
  year: number;
  mileage: number;
}
export interface Service extends Entity {
  name: string;
  description: string;
  duration: 30 | 60 | 90;
  price_cents: number;
  icon: string;
  active: boolean;
}
export interface Technician extends Entity {
  name: string;
  role: string;
  color: string;
  active: boolean;
}
export interface OrderPart {
  inventory_id: number;
  sku: string;
  name: string;
  quantity: number;
  unit_price_cents: number;
}
export interface WorkOrder extends Entity {
  pricing_mode: "manual" | "detailed";
  labor_cents: number;
  parts: OrderPart[];
  materials_consumed: boolean;
  consumed_date?: string;
  vehicle_id: number;
  technician_id: number;
  title: string;
  status: "pendiente" | "en_curso" | "listo" | "entregado";
  estimate_cents: number;
  date: string;
  notes: string;
}
export interface Appointment extends Entity {
  customer_id: number;
  vehicle_id: number;
  service_id: number;
  date: string;
  time: string;
  status: "confirmada" | "en_taller" | "completada" | "cancelada";
  notes: string;
  reference: string;
  source: "admin" | "online";
  duration: number;
  service_name: string;
  quoted_price_cents: number;
}
export interface Invoice extends Entity {
  pricing_mode?: "manual" | "detailed";
  labor_cents?: number;
  parts?: OrderPart[];
  order_title?: string;
  order_id: number;
  customer_id: number;
  number: string;
  subtotal_cents: number;
  tax_cents: number;
  total_cents: number;
  paid: boolean;
  date: string;
  paid_date?: string;
}
export interface InventoryItem extends Entity {
  name: string;
  sku: string;
  quantity: number;
  min_stock: number;
  price_cents: number;
}
export interface Supplier extends Entity {
  name: string;
  phone: string;
  email: string;
  address: string;
  notes: string;
  active: boolean;
}
export type PurchaseStatus = "borrador" | "pedido" | "recibido" | "cancelado";
export interface PurchaseLine {
  inventory_id: number;
  sku: string;
  name: string;
  quantity: number;
  unit_cost_cents: number;
}
export interface PurchaseOrder extends Entity {
  number: string;
  supplier_id: number;
  supplier_name: string;
  lines: PurchaseLine[];
  total_cents: number;
  notes: string;
  status: PurchaseStatus;
  date: string;
  received_date?: string;
}
export interface StockMovement extends Entity {
  inventory_id: number;
  sku: string;
  item_name: string;
  delta: number;
  balance: number;
  source: "initial" | "manual" | "correction" | "purchase" | "work_order";
  work_order_id: number | null;
  reason: string;
  purchase_order_id: number | null;
  created_at: string;
}
export interface Activity extends Entity {
  date: string;
  message: string;
  kind: string;
}
export interface State {
  schema_version: 4;
  next_id: number;
  settings: Settings;
  customers: Customer[];
  vehicles: Vehicle[];
  services: Service[];
  technicians: Technician[];
  orders: WorkOrder[];
  appointments: Appointment[];
  invoices: Invoice[];
  inventory: InventoryItem[];
  activity: Activity[];
  suppliers: Supplier[];
  purchase_orders: PurchaseOrder[];
  stock_movements: StockMovement[];
}
/** Legacy dynamic form boundary; persisted collections use explicit interfaces above. */
export type Row = Record<string, any>;
