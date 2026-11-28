export function JsxStructureFixture({ items, cond, Tag, props, onClick, fallback }: any) {
  return (
    <>
      {cond ? (
        <Tag {...props} data-x="a" onClick={onClick}>
          Hello <b>world</b>!
        </Tag>
      ) : fallback}
      {cond && items.map((item: any, index: number) => {
        if (!item.visible) return null
        return <li key={item.id}>{index}: {item.label}</li>
      })}
      <section>{items.map((item: any) => <i key={item.id}>{item.label}</i>)}</section>
    </>
  )
}
