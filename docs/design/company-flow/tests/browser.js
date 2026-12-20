"use strict";

const assert = require("node:assert/strict");
const { spawn } = require("node:child_process");
const { once } = require("node:events");
const { mkdtemp, realpath, rm } = require("node:fs/promises");
const { tmpdir } = require("node:os");
const { dirname, join } = require("node:path");

async function openBrowser(test) {
  const temp = await realpath(tmpdir());
  const profile = await mkdtemp(join(temp, "brokerist-t025-"));
  const executable = process.env.BROKERIST_CHROME
    || "C:/Program Files/Google/Chrome/Application/chrome.exe";
  const chrome = spawn(executable, [
    "--headless=new", "--remote-debugging-pipe", "--no-first-run",
    "--disable-background-networking", "--disable-component-update",
    "--user-data-dir=" + profile, "about:blank",
  ], { stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"], windowsHide: true });
  const closed = new Promise(resolve => chrome.once("close", resolve));
  const pending = new Map();
  const errors = [];
  const requests = [];
  let lastId = 0;
  let sessionId;
  let buffer = "";

  function fail(error) {
    for (const { reject } of pending.values()) reject(error);
    pending.clear();
  }

  chrome.on("error", fail);
  chrome.on("exit", () => fail(new Error("Chrome завершился")));
  chrome.stdio[3].on("error", fail);
  chrome.stdio[4].setEncoding("utf8").on("data", chunk => {
    buffer += chunk;
    for (let split = buffer.indexOf("\0"); split !== -1; split = buffer.indexOf("\0")) {
      const { id, method, params, result, error } = JSON.parse(buffer.slice(0, split));
      buffer = buffer.slice(split + 1);
      const response = pending.get(id);
      if (response) {
        pending.delete(id);
        if (error) response.reject(new Error(JSON.stringify(error)));
        else response.resolve(result);
      }
      if (method === "Runtime.exceptionThrown") errors.push(params.exceptionDetails);
      if (method === "Log.entryAdded" && params.entry.level === "error") errors.push(params.entry.text);
      if (method === "Network.loadingFailed" && !params.canceled) errors.push(params.errorText);
      if (method === "Network.requestWillBeSent") requests.push(params.request.url);
    }
  });

  function send(method, params = {}) {
    return new Promise((resolve, reject) => {
      const id = ++lastId;
      pending.set(id, { resolve, reject });
      chrome.stdio[3].write(JSON.stringify({ id, method, params, sessionId }) + "\0");
    });
  }

  test.after(async () => {
    if (chrome.pid && chrome.exitCode === null) {
      // Закрытие входного канала завершает сеанс Chrome и его дочерние процессы.
      chrome.stdio[3].end();
    }
    await closed;
    const target = await realpath(profile);
    assert.equal(dirname(target), temp);
    assert.equal(target, profile);
    await rm(target, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  });

  await once(chrome, "spawn");
  const { targetInfos } = await send("Target.getTargets");
  ({ sessionId } = await send("Target.attachToTarget", {
    targetId: targetInfos.find(row => row.type === "page").targetId,
    flatten: true,
  }));
  for (const domain of ["Page", "Log", "Runtime", "Network"]) await send(domain + ".enable");
  await send("Network.emulateNetworkConditions", {
    offline: true, latency: 0, downloadThroughput: 0, uploadThroughput: 0,
  });

  async function evaluate(expression) {
    const response = await send("Runtime.evaluate", {
      expression, returnByValue: true, awaitPromise: true,
    });
    assert.equal(response.exceptionDetails, undefined, JSON.stringify(response.exceptionDetails));
    return response.result.value;
  }

  return { send, evaluate, requests, errors };
}

module.exports = { openBrowser };
