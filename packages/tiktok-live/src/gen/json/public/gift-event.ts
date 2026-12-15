// Generated file. Do not edit manually.
// Source: schema/json/public/gift-event.schema.json

export type GiftEvent = {
  method: string;
  msgId?: string;
  isHistory?: boolean;
} & {
  type: "gift";
  user: {
    userId: string;
    nickname: string;
    uniqueId: string;
    secUid: string;
    avatarUrl?: string;
  };
  toUser: {
    userId: string;
    nickname: string;
    uniqueId: string;
    secUid: string;
    avatarUrl?: string;
  };
  giftId: string;
  giftName: string;
  diamondCount: number;
  repeatCount: number;
  comboCount: number;
  groupId: string;
  repeatEnd: boolean;
  streakable?: boolean;
  giftType?: number;
  duration?: number;
  primaryEffectId?: string;
  colorId?: string;
  colorEffectId?: string;
  groupCount?: number;
  fanTicketCount?: number;
  isFirstSent?: boolean;
  displayDurationMs?: string;
  trayDisplayText?: string;
  tray?: {
    canMirror?: boolean;
    trayDynamicImgUrl?: string;
    trayNormalBgImgUrl?: string;
    traySmallBgImgUrl?: string;
    rightTagBgImgUrl?: string;
    trayNormalBgColor?: Array<string>;
    traySmallBgColor?: Array<string>;
    rightTagBgColor?: Array<string>;
    rightTagText?: string;
    trayNameTextColor?: string;
    trayDescTextColor?: string;
    rightTagJumpSchema?: string;
    giftTrayJumpSchema?: string;
  };
  matchInfo?: {
    critical?: string;
    effectCardInUse?: boolean;
    multiplierType?: number;
    multiplierValue?: string;
  };
  giftAsset?: {
    resourceUri?: string;
    resourceUrl?: string;
    md5?: string;
    resourceType?: number;
    size?: string;
    giftDuration?: string;
    videoResourceCount?: number;
    videoResources?: Array<{
        typeName?: string;
        url?: string;
        md5?: string;
      }>;
  };
  assetBundle?: {
    assetCount?: number;
    streamBasicAssetId?: string;
    streamExtraAssetIdCount?: number;
    streamExtraAssetIds?: Array<string>;
    prefabEffectIdCount?: number;
    prefabEffectIds?: Array<string>;
  };
  giftEffect?: {
    assetCount?: number;
    streamBasicAssetId?: string;
    streamExtraAssetIdCount?: number;
    streamExtraAssetIds?: Array<string>;
    hasSpecs?: boolean;
    prefabTemplateAssetId?: string;
    prefabAssetIdCount?: number;
    prefabAssetIds?: Array<string>;
    lynxAssetIdCount?: number;
    lynxAssetIds?: Array<string>;
    hasCrossScreenSticker?: boolean;
    hasSerialSpec?: boolean;
  };
  giftIconUrl?: string;
};

export const GiftEventSchema = {
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://ttl-live.dev/schema/public/gift-event.schema.json",
  "title": "ttl-live Gift Event",
  "x-typescript-name": "GiftEvent",
  "allOf": [
    {
      "$schema": "https://json-schema.org/draft/2020-12/schema",
      "$id": "https://ttl-live.dev/schema/public/base-event.schema.json",
      "title": "ttl-live Base Event",
      "x-typescript-name": "BaseEvent",
      "type": "object",
      "properties": {
        "method": {
          "type": "string"
        },
        "msgId": {
          "type": "string",
          "pattern": "^[0-9]+$"
        },
        "isHistory": {
          "type": "boolean"
        }
      },
      "required": [
        "method"
      ],
      "additionalProperties": true,
      "x-typescript-no-index": true
    },
    {
      "type": "object",
      "properties": {
        "type": {
          "const": "gift"
        },
        "user": {
          "$schema": "https://json-schema.org/draft/2020-12/schema",
          "$id": "https://ttl-live.dev/schema/public/event-user.schema.json",
          "title": "ttl-live Event User",
          "x-typescript-name": "EventUser",
          "type": "object",
          "properties": {
            "userId": {
              "type": "string",
              "pattern": "^[0-9]+$"
            },
            "nickname": {
              "type": "string"
            },
            "uniqueId": {
              "type": "string"
            },
            "secUid": {
              "type": "string"
            },
            "avatarUrl": {
              "type": "string",
              "format": "uri"
            }
          },
          "required": [
            "userId",
            "nickname",
            "uniqueId",
            "secUid"
          ],
          "additionalProperties": false
        },
        "toUser": {
          "$schema": "https://json-schema.org/draft/2020-12/schema",
          "$id": "https://ttl-live.dev/schema/public/event-user.schema.json",
          "title": "ttl-live Event User",
          "x-typescript-name": "EventUser",
          "type": "object",
          "properties": {
            "userId": {
              "type": "string",
              "pattern": "^[0-9]+$"
            },
            "nickname": {
              "type": "string"
            },
            "uniqueId": {
              "type": "string"
            },
            "secUid": {
              "type": "string"
            },
            "avatarUrl": {
              "type": "string",
              "format": "uri"
            }
          },
          "required": [
            "userId",
            "nickname",
            "uniqueId",
            "secUid"
          ],
          "additionalProperties": false
        },
        "giftId": {
          "type": "string",
          "pattern": "^[0-9]+$"
        },
        "giftName": {
          "type": "string"
        },
        "diamondCount": {
          "type": "integer",
          "minimum": 0,
          "maximum": 9007199254740991
        },
        "repeatCount": {
          "type": "integer",
          "minimum": 0,
          "maximum": 9007199254740991
        },
        "comboCount": {
          "type": "integer",
          "minimum": 0,
          "maximum": 9007199254740991
        },
        "groupId": {
          "type": "string",
          "pattern": "^[0-9]+$"
        },
        "repeatEnd": {
          "type": "boolean"
        },
        "streakable": {
          "type": "boolean"
        },
        "giftType": {
          "type": "integer"
        },
        "duration": {
          "type": "integer"
        },
        "primaryEffectId": {
          "type": "string",
          "pattern": "^-?[0-9]+$"
        },
        "colorId": {
          "type": "string",
          "pattern": "^-?[0-9]+$"
        },
        "colorEffectId": {
          "type": "string",
          "pattern": "^-?[0-9]+$"
        },
        "groupCount": {
          "type": "integer"
        },
        "fanTicketCount": {
          "type": "integer"
        },
        "isFirstSent": {
          "type": "boolean"
        },
        "displayDurationMs": {
          "type": "string",
          "pattern": "^-?[0-9]+$"
        },
        "trayDisplayText": {
          "type": "string"
        },
        "tray": {
          "type": "object",
          "properties": {
            "canMirror": {
              "type": "boolean"
            },
            "trayDynamicImgUrl": {
              "type": "string",
              "format": "uri"
            },
            "trayNormalBgImgUrl": {
              "type": "string",
              "format": "uri"
            },
            "traySmallBgImgUrl": {
              "type": "string",
              "format": "uri"
            },
            "rightTagBgImgUrl": {
              "type": "string",
              "format": "uri"
            },
            "trayNormalBgColor": {
              "type": "array",
              "items": {
                "type": "string"
              }
            },
            "traySmallBgColor": {
              "type": "array",
              "items": {
                "type": "string"
              }
            },
            "rightTagBgColor": {
              "type": "array",
              "items": {
                "type": "string"
              }
            },
            "rightTagText": {
              "type": "string"
            },
            "trayNameTextColor": {
              "type": "string"
            },
            "trayDescTextColor": {
              "type": "string"
            },
            "rightTagJumpSchema": {
              "type": "string"
            },
            "giftTrayJumpSchema": {
              "type": "string"
            }
          },
          "additionalProperties": false
        },
        "matchInfo": {
          "type": "object",
          "properties": {
            "critical": {
              "type": "string",
              "pattern": "^-?[0-9]+$"
            },
            "effectCardInUse": {
              "type": "boolean"
            },
            "multiplierType": {
              "type": "integer"
            },
            "multiplierValue": {
              "type": "string",
              "pattern": "^-?[0-9]+$"
            }
          },
          "additionalProperties": false
        },
        "giftAsset": {
          "type": "object",
          "properties": {
            "resourceUri": {
              "type": "string"
            },
            "resourceUrl": {
              "type": "string",
              "format": "uri"
            },
            "md5": {
              "type": "string",
              "pattern": "^[0-9a-fA-F]{32}$"
            },
            "resourceType": {
              "type": "integer"
            },
            "size": {
              "type": "string",
              "pattern": "^-?[0-9]+$"
            },
            "giftDuration": {
              "type": "string",
              "pattern": "^-?[0-9]+$"
            },
            "videoResourceCount": {
              "type": "integer"
            },
            "videoResources": {
              "type": "array",
              "items": {
                "type": "object",
                "properties": {
                  "typeName": {
                    "type": "string"
                  },
                  "url": {
                    "type": "string",
                    "format": "uri"
                  },
                  "md5": {
                    "type": "string",
                    "pattern": "^[0-9a-fA-F]{32}$"
                  }
                },
                "additionalProperties": false
              }
            }
          },
          "additionalProperties": false
        },
        "assetBundle": {
          "type": "object",
          "properties": {
            "assetCount": {
              "type": "integer"
            },
            "streamBasicAssetId": {
              "type": "string",
              "pattern": "^-?[0-9]+$"
            },
            "streamExtraAssetIdCount": {
              "type": "integer"
            },
            "streamExtraAssetIds": {
              "type": "array",
              "items": {
                "type": "string",
                "pattern": "^-?[0-9]+$"
              }
            },
            "prefabEffectIdCount": {
              "type": "integer"
            },
            "prefabEffectIds": {
              "type": "array",
              "items": {
                "type": "string",
                "pattern": "^-?[0-9]+$"
              }
            }
          },
          "additionalProperties": false
        },
        "giftEffect": {
          "type": "object",
          "properties": {
            "assetCount": {
              "type": "integer"
            },
            "streamBasicAssetId": {
              "type": "string",
              "pattern": "^-?[0-9]+$"
            },
            "streamExtraAssetIdCount": {
              "type": "integer"
            },
            "streamExtraAssetIds": {
              "type": "array",
              "items": {
                "type": "string",
                "pattern": "^-?[0-9]+$"
              }
            },
            "hasSpecs": {
              "type": "boolean"
            },
            "prefabTemplateAssetId": {
              "type": "string",
              "pattern": "^-?[0-9]+$"
            },
            "prefabAssetIdCount": {
              "type": "integer"
            },
            "prefabAssetIds": {
              "type": "array",
              "items": {
                "type": "string",
                "pattern": "^-?[0-9]+$"
              }
            },
            "lynxAssetIdCount": {
              "type": "integer"
            },
            "lynxAssetIds": {
              "type": "array",
              "items": {
                "type": "string",
                "pattern": "^-?[0-9]+$"
              }
            },
            "hasCrossScreenSticker": {
              "type": "boolean"
            },
            "hasSerialSpec": {
              "type": "boolean"
            }
          },
          "additionalProperties": false
        },
        "giftIconUrl": {
          "type": "string",
          "format": "uri"
        }
      },
      "required": [
        "type",
        "user",
        "toUser",
        "giftId",
        "giftName",
        "diamondCount",
        "repeatCount",
        "comboCount",
        "groupId",
        "repeatEnd"
      ],
      "additionalProperties": true,
      "x-typescript-no-index": true
    }
  ]
} as const;
