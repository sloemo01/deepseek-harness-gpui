export function JsxStructureFixture({ items, cond, Tag, props, onClick, fallback }: any) {
  if (!items) return <p role="alert">missing</p>
  return (
    <>
      {cond ? (
        <Tag {...props} data-x="a" onClick={(event) => { onClick(event) }}>
          Hello <b>world</b>!
        </Tag>
      ) : fallback}
      {cond && items.map((item: any, index: number) => {
        if (!item.visible) return null
        const error = item.error === undefined ? null : <em role="alert">{item.error}</em>
        return <li key={item.id}>{index}: {item.label}{error}</li>
      })}
      <section>{items.map((item: any) => <i key={item.id}>{item.label}</i>)}</section>
    </>
  )
}
