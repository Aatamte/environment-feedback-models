# Good: specific exception, type hints, context manager
def load_data(path: Path) -> pd.DataFrame:
    try:
        df = pd.read_csv(path)
        return df
    except FileNotFoundError:
        logging.error(f"Data file not found: {path}")
        raise

# Bad: bare except, string path, no type hints
def load_data_bad(path):
    try:
        df = pd.read_csv(path)
        return df
    except:
        print("something went wrong")
        return None

# Bad: SQL string interpolation
def query_bad(conn, table_name, user_id):
    return conn.execute(f"SELECT * FROM {table_name} WHERE id = {user_id}")

# Good: parameterized query
def query_good(conn, user_id: int) -> list:
    return conn.execute("SELECT * FROM users WHERE id = ?", (user_id,)).fetchall()
