// Good: proper validation, typed response, correct status codes
async function createUser(req: Request, res: Response): Promise<void> {
  const parsed = CreateUserSchema.safeParse(req.body);
  if (!parsed.success) {
    res.status(400).json({ data: null, error: { message: parsed.error.message, code: "VALIDATION" } });
    return;
  }
  const user = await prisma.user.create({ data: parsed.data });
  res.status(201).json({ data: user, error: null });
}

// Bad: no validation, any type, generic 500, logs sensitive data
async function createUserBad(req: any, res: any) {
  try {
    const user = await prisma.user.create({ data: req.body });
    res.json(user);
  } catch (e) {
    console.log("Failed to create user:", req.body.password);
    res.status(500).json({ error: "internal error" });
  }
}

// Bad: raw SQL, CORS wildcard
app.use(cors({ origin: "*" }));
const result = await prisma.$queryRawUnsafe(`SELECT * FROM users WHERE name = '${name}'`);
