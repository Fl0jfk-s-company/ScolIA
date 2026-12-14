#if os(iOS)
import PDFKit
import ScolIACore
import SwiftUI

/// Bulletins scolaires de l'enfant (socle 23), miroir de `BulletinsScolaires.kt`, en lecture seule : les versions publiées,
/// puis le bulletin figé. Le PDF et la demande d'explication se font sur le web. Rien en cache hors ligne.
struct EcranBulletins: View {
    let modele: AppModele
    /// Compte élève : ses propres bulletins ; `nil` pour une famille, qui choisit l'enfant.
    var eleveId: String?
    @State private var ouvert: String?

    var body: some View {
        if let id = ouvert {
            DetailBulletinEcran(modele: modele, id: id) { ouvert = nil }
        } else {
            liste
        }
    }

    private var liste: some View {
        Group {
            if let eleveId {
                liste(eleveId: eleveId, prenom: nil)
            } else {
                AvecEnfants(modele: modele) { enfant in liste(eleveId: enfant.id, prenom: enfant.prenom) }
            }
        }
        .navigationTitle("Bulletins")
        .masqueSiCapture()
    }

    private func liste(eleveId: String, prenom: String?) -> some View {
        List {
            Chargeur(modele: modele, cle: "bulletins-\(eleveId)", charger: {
                Lecture(valeur: BulletinsScolaires.ordonner(try await modele.client!.bulletinsEleve(eleveId)), horsLigne: false, horodatage: Date())
            }) { bulletins, _ in
                if bulletins.isEmpty { Text("Aucun bulletin publié" + (prenom.map { " pour \($0)" } ?? "") + ".") }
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
            Section {
                NavigationLink("Voir le bulletin en PDF") { PdfBulletin(modele: modele, id: id) }
                Text(BulletinsScolaires.mentionWeb).font(.footnote).foregroundStyle(.secondary)
            }
        }
        .navigationTitle("Bulletin")
        .masqueSiCapture()
    }
}

/// Le bulletin en PDF, affiché dans l'appli (en mémoire, aucun partage ni copie durable) sur un geste explicite.
private struct PdfBulletin: View {
    let modele: AppModele
    let id: String
    @State private var pdf: PDFDocument?
    @State private var erreur: String?

    var body: some View {
        Group {
            if let p = pdf {
                VueSurPdf(document: p)
            } else if let e = erreur {
                Form { MessageErreur(texte: e) }
            } else {
                ProgressView("Ouverture du bulletin…")
            }
        }
        .navigationTitle("Bulletin")
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
        .task { await charger() }
    }

    @MainActor
    private func charger() async {
        do {
            let d = try await modele.client!.bulletinPdf(id)
            if CoffreDocuments.estPdf(d), let p = PDFDocument(data: d) { pdf = p } else { erreur = BulletinsScolaires.messagePdfIllisible }
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}

/// Écran du module (registre).
let ecranBulletins = EcranDeclare(.bulletins) { EcranBulletins(modele: $0.modele, eleveId: $0.me.eleveId) }
#endif
