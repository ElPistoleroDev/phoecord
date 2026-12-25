import assert from "node:assert/strict";
import { test } from "node:test";
import { restartOf } from "./restart.ts";

test("the loader's restart list is read, constants followed", () => {
  for (const id of ["spotify_tweaks", "web_screen_share", "horizontal_server_list", "usrbg", "decor"]) assert.notEqual(restartOf(id), "live", id);
  assert.equal(restartOf("app_icon"), "settings");
  assert.equal(restartOf("fake_deafen"), "live");
});
