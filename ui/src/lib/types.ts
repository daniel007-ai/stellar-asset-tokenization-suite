// UI Type Definitions
// Re-exported for component use. Mirrors the SDK types but kept independent
// to avoid tight coupling with the SDK package.

export type AssetType =
  | 'real_estate'
  | 'commodity'
  | 'invoice'
  | 'security'
  | 'bond'
  | 'art'
  | 'intellectual_property';

export interface AssetInfo {
  name: string;
  symbol: string;
  totalSupply: string;
  decimals: number;
  assetType: AssetType;
  metadata: Record<string, string>;
  complianceRegistry: string;
  dividendDistributor: string;
  tokenAddress: string;
  createdAt: Date;
  isPaused: boolean;
  isFrozen: boolean;
}

export interface Balance {
  amount: string;
  lockedAmount: string;
  votingPower: string;
  lastDividendClaim: Date;
}

export interface AssetHolding {
  asset: AssetInfo;
  balance: Balance;
  value: string;
  percentage: number;
  dividends: string;
}

export interface Portfolio {
  assets: AssetHolding[];
  totalValue: string;
  totalDividends: string;
  votingPower: string;
}

export interface DeploymentOptions {
  name: string;
  symbol: string;
  totalSupply: string;
  decimals: number;
  assetType: AssetType;
  metadata: Record<string, string>;
  complianceRegistry: string;
  dividendDistributor: string;
}
