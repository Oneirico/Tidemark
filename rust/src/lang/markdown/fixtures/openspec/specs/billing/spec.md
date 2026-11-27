# billing Specification

## Purpose
Invoices are issued and kept.

## Requirements
### Requirement: Invoices are issued
The system SHALL issue an invoice for every completed order.

#### Scenario: An order completes
- **WHEN** an order completes
- **THEN** an invoice is issued for its total
