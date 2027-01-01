#if os(iOS)
import PDFKit
import ScolIACore
import SwiftUI

/// Mes factures (socle 24), miroir de `FacturesFamille.kt` : solde, échéances, factures, mandats, accord sur les avances.
/// Rien en cache hors ligne.
struct EcranFactures: View {
    let modele: AppModele

    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "accords-credit", charger: {
                Lecture(valeur: try await modele.client!.mesAccordsCredit(), horsLigne: false, horodatage: Date())
            }) { accords, recharger in
                let demandes = accords.filter { $0.demande }
                if !demandes.isEmpty {
                    Section("Mes avances") {
                        Text(FacturesFamille.mentionAvances)
                        if let e = erreur { MessageErreur(texte: e) }
                        ForEach(demandes) { a in
                            Text(a.etat)
                            Button(a.donne ? "Retirer mon accord" : "Donner mon accord") { choisir(a, recharger) }
                                .disabled(envoi)
                        }
                    }
                }
            }
            Chargeur(modele: modele, cle: "factures-famille", charger: {
                Lecture(valeur: try await modele.client!.financesFamille(), horsLigne: false, horodatage: Date())
            }) { espace, _ in
                let comptes = espace.comptes ?? []
                if comptes.isEmpty { Text("Aucun compte de facturation à votre nom.") }
                ForEach(Array(comptes.enumerated()), id: \.offset) { _, c in
                    Section(c.foyer ?? "") {
                        Text(FacturesFamille.solde(c))
                        ForEach((espace.releves ?? []).first(where: { $0.foyerId == c.foyerId })?.lignes ?? [], id: \.self) { Text($0) }
                        ForEach(Array((c.soldesComptabilite ?? []).enumerated()), id: \.offset) { _, s in Text(FacturesFamille.soldeComptabilite(s)) }
                        ForEach(Array(FacturesFamille.prochaines(c).enumerated()), id: \.offset) { _, e in
                            Ligne(
                                titre: "\(e.factureNumero ?? "") · \(e.echeance.libelle ?? "")", detail: FacturesFamille.detailEcheance(e),
                                droite: FacturesFamille.date(e.echeance.dateEcheance)
                            )
                        }
                        ForEach(FacturesFamille.visibles(c.factures ?? [])) { f in
                            Ligne(titre: "\(f.numero ?? "") · \(f.libelle ?? "")", detail: FacturesFamille.detailFacture(f))
                            NavigationLink("Voir en PDF") { VisionneuseFacture(modele: modele, id: f.id) }
                        }
                        ForEach(Array((c.mandats ?? []).enumerated()), id: \.offset) { _, m in
                            Text("Mandat \(m.rum ?? "") · \(m.ibanMasque ?? "") · \(m.titulaire ?? "")").font(Academie.police(.footnote))
                        }
                    }
                }
            }
            Section { Text(FacturesFamille.mentionWeb).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
        }
        .navigationTitle("Mes factures")
        .masqueSiCapture()
    }

    private func choisir(_ a: AccordCredit, _ recharger: @escaping () -> Void) {
        erreur = nil
        envoi = true
        Task { @MainActor in
            defer { envoi = false }
            do {
                _ = try await modele.cles.executer("accord-credit:\(a.foyerId):\(!a.donne)") { k in
                    try await modele.client!.choisirAccordCredit(a.foyerId, donne: !a.donne, cle: k)
                }
                recharger()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

private struct VisionneuseFacture: View {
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
                ProgressView("Ouverture de la facture…")
            }
        }
        .navigationTitle("Facture")
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
        .task { await charger() }
    }

    @MainActor
    private func charger() async {
        do {
            let d = try await modele.client!.facturePdf(id)
            if let p = PDFDocument(data: d) { pdf = p } else { erreur = "Cette facture ne peut pas être affichée." }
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
let ecranFactures = EcranDeclare(.factures) { EcranFactures(modele: $0.modele) }
#endif
