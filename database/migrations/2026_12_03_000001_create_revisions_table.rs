use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("revisions", |table| {
            table.id();
            // The model's morph name (`post`) and key. Keys are integers, like the PHP package's unsignedBigInteger.
            table.string("revisionable_type");
            table.big_integer("revisionable_id").unsigned();
            table.big_integer("user_id").unsigned().nullable();
            table.string("key");
            table.text("old_value").nullable();
            table.text("new_value").nullable();
            table.timestamps();

            table.index(["revisionable_id", "revisionable_type"]);
        })
        .await
}
