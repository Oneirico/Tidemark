## ADDED Requirements
### Requirement: Invoices are numbered
The system SHALL give every invoice the next number of its workspace.

#### Scenario: Two invoices in one workspace
- **WHEN** two invoices are issued in one workspace
- **THEN** the second's number is one more than the first's

## MODIFIED Requirements
### Requirement: Invoices are issued
The system SHALL issue an invoice for every completed order.

#### Scenario: An order completes
- **WHEN** an order completes
- **THEN** an invoice is issued for its total
