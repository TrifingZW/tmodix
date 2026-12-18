import { expect, test } from "@playwright/test";

test("未登录访问受保护页面跳转登录页", async ({ page }) => {
  await page.goto("/");

  await expect(page).toHaveURL(/\/login$/);
  await expect(page).toHaveTitle("Tmodix");
  await expect(page.getByRole("heading", { name: "Tmodix 管理后台" })).toBeVisible();
  await expect(page.locator('input[type="password"]')).toBeVisible();
});

test("管理员登录后进入概览页", async ({ page }) => {
  await page.goto("/login");

  await page.locator('input[type="text"]').fill("admin");
  await page.locator('input[type="password"]').fill("admin123");
  await page.getByRole("button", { name: "登录" }).click();

  await expect(page).toHaveURL(/\/$/);
  await expect(page.getByRole("navigation", { name: "主导航" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "服务器状态" })).toBeVisible();
});
