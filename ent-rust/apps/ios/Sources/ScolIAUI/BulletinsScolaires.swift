#if os(iOS)
import ScolIACore
import SwiftUI

/// Bulletins scolaires de l'enfant (socle 23), miroir de `BulletinsScolaires.kt`, en lecture seule : les versions publiées,
/// puis le bulletin figé. Le PDF et la demande d'explication se font sur le web. Rien en cache hors ligne.
struct EcranBulletins: View {
    let modele: AppModele
    @State private var ouvert: String?

    var body: some View {
        if let id = ouvert {
            DetailBulletinEcran(modele: modele, id: id) { ouvert = nil }
        } else {
            liste
        }
    }

    private var liste: some View {
        AvecEnfants(modele: modele) { enfant in
            List {
                Chargeur(modele: modele, cle: "bulletins-\(enfant.id)", charger: {
                    Lecture(valeur: BulletinsScolaires.ordonner(try await modele.client!.bulletinsEleve(enfant.id)), horsLigne: false, horodatage: Date())
                }) { bulletins, _ in
                    if bulletins.isEmpty { Text("Aucun bulletin publié pour \(enfant.prenom).") }
                    ForEach(bulletins) { b in
                        Button { ouvert = b.id } label: {
                            Ligne(titre: BulletinsScolaires.titre(b), detail: BulletinsScolaires.detail(b))
                        }
                        .buttonStyle(.plain)
                    }
                }
                Section { Text(BulletinsScolaires.mentionWeb).font(.footnote).foregroundStyle(.secondary) }
            }
        }
        .navigationTitle("Bulletins")
        .masqueSiCapture()
    }
}

private struct DetailBulletinEcran: View {
    let modele: AppModele
    let id: String
    let retour: () -> Void

    var body: some View {
        List {
            Section { Button("Retour aux bulletins", action: retour) }
            Chargeur(modele: modele, cle: "bulletin-detail-\(id)", charger: {
                Lecture(valeur: try await modele.client!.detailBulletin(id), horsLigne: false, horodatage: Date())
            }) { d, _ in
                Section("\(d.contenu.periodeLibelle ?? "") · \(d.contenu.elevePrenom ?? "")") {
                    if let c = d.contenu.classe { Text(c).foregroundStyle(.secondary) }
                    ForEach(BulletinsScolaires.synthese(d.contenu), id: \.self) { Text($0) }
                }
                Section {
                    ForEach(Array((d.contenu.lignes ?? []).enumerated()), id: \.offset) { _, l in
                        VStack(alignment: .leading) {
                            Ligne(titre: l.matiere, detail: BulletinsScolaires.ligne(l))
                            if let a = l.appreciation?.trimmingCharacters(in: .whitespacesAndNewlines), !a.isEmpty {
                                Text(a).font(.footnote).foregroundStyle(.secondary)
                            }
                        }
                    }
                }
            }
            Section { Text(BulletinsScolaires.mentionWeb).font(.footnote).foregroundStyle(.secondary) }
        }
        .navigationTitle("Bulletin")
        .masqueSiCapture()
    }
}

/// Écran du module (registre).
let ecranBulletins = EcranDeclare(.bulletins) { EcranBulletins(modele: $0.modele) }
#endif
