export type ArmState = 'offline' | 'online' | 'needs_update'

/** `missing` is the arm's sentence for why it cannot run them. */
export type ArmWorkbenches = 'ready' | { missing: string }

/** `ready` means that the arm can be asked to update. The rest say how far it is. */
export type ArmUpdateState = 'ready' | 'asked' | 'waiting_for_package' | 'installing' | 'failed'

/** Another computer of the owner that joined this hub. */
export interface Arm {
  id: string
  name: string
  state: ArmState
  joined_at: string
  /** The last time the hub heard from it. Absent when it never connected. */
  last_seen_at?: string
  /** There when the state is `needs_update`. */
  update?: {
    /** Absent when the arm is too old to name one. */
    arm_version?: string
    hub_version: string
    /** Absent when the arm cannot be updated from here: it is too old for that, or newer than the hub. */
    state?: ArmUpdateState
    /** The arm's sentence for why it failed. Only with `failed`. */
    message?: string
  }
  /** As the arm said when it connected. Only an online arm has it, and not one that said nothing. */
  workbenches?: ArmWorkbenches
}

/** `GET /api/v1/arms`. */
export interface ArmsResponse {
  v: number
  arms: Arm[]
  /** The hub's `--public-url`, when it has one. */
  public_url?: string
}

/** A sandbox that a space has on an arm. */
export interface Workbench {
  /** Tells it from another that had or gets its name. */
  id: string
  name: string
  space_id: string
  space_name: string
  /** The name of the agent. Absent when the space has it no more. */
  opened_by?: string
  opened_at: string
}

/** `GET /api/v1/arms/{arm_id}/workbenches`: those of every space, the oldest first. */
export interface WorkbenchesResponse {
  v: number
  workbenches: Workbench[]
}

/** `POST /api/v1/arms/codes`. The code joins one computer. */
export interface ArmCodeResponse {
  v: number
  code: string
  expires_at: string
}
