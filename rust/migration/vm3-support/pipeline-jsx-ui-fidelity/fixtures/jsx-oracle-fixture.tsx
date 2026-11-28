type Item = { id: string; label: string; icon?: string }

export function Visible(props: { items: Item[]; show: boolean; t: (key: string) => string; Tag: 'section' | 'aside' }) {
  const dynamicProps = { role: 'group' as const }
  return <main className="base" {...dynamicProps} data-visible="yes" onClick={() => console.log('open')}>
    {/* oracle comments must survive */}
    {props.show && <section className="conditional">
      <img src={props.items[0]?.icon} alt="" />
      <strong>{props.t('title')}</strong>
    </section>}
    <>
      {props.items.map(item => <span key={item.id}>{item.label}</span>)}
    </>
    <props.Tag aria-label={props.t('dynamic')}> / </props.Tag>
  </main>
}

export function SecondRoot() {
  return <svg aria-hidden><path d="M0 0" /></svg>
}
