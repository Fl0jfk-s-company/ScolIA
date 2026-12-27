#if os(iOS)
import ScolIACore
import SwiftUI

let ecranFacturesAViser = EcranDeclare(.facturesAViser) { EcranFacturesAViser(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func ouvertSinon<T>(_ vide: T, _ lire: () async throws -> T) async throws -> T {
    do { return try await lire() } catch ErreurApi.interdit { return vide } catch ErreurApi.introuvable { return vide }
}

/// Factures fournisseurs à viser (socle 48, CG-M1, lot CG6), miroir de `FacturesAViser.kt` : les factures rapprochées (premier
/// visa) et celles qui attendent le visa de la direction, avec le détail et le rapprochement à la commande. Le serveur décide de
/// tout (droits, seuil de direction, séparation des tâches). Dépôt, écarts, paiements et écritures se font sur le web.
struct EcranFacturesAViser: View {
    let modele: AppModele
    @State private var version = 0
    @State private var message: String?

    var body: some View {
        List {
            if let message { Text(message).font(Academie.police(.footnote)).foregroundStyle(.red) }
            Chargeur(modele: modele, cle: "factures-a-viser-\(version)", charger: {
                direct(try await ouvertSinon([FactureAViser]()) {
                    var toutes: [FactureAViser] = []
                    for e in FacturesAViser.etatsAViser { toutes += try await modele.client!.facturesAViser(e) }
                    return toutes
                })
            }) { l, _ in
                Section("Factures à viser") {
                    if l.isEmpty { Text("Aucune facture à viser.") }
                    ForEach(l) { f in FactureVue(modele: modele, f: f, termine: fini) }
                }
            }
            Text("Le dépôt, les écarts, les paiements et les écritures se font sur le web.").font(Academie.police(.footnote))
        }
        .navigationTitle("Factures à viser")
    }

    private func fini(_ retour: String?) {
        message = retour
        version += 1
    }
}

private struct FactureVue: View {
    let modele: AppModele
    let f: FactureAViser
    let termine: (String?) -> Void
    @State private var detail: DetailFactureAViser?
    @State private var envoi = false
    @State private var visa = false
    @State private var litige = false
    @State private var motif = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Ligne(titre: "\(f.fournisseurNom) · \(f.numero)",
                  detail: "\(FacturesAViser.montant(f)) TTC · échéance \(FacturesAViser.jour(f.dateEcheance))",
                  droite: FacturesAViser.libelleEtat(f.etat))
            if !f.referenceFournisseur.isEmpty { Text("Réf. fournisseur \(f.referenceFournisseur)").font(Academie.police(.footnote)) }
            Button(detail == nil ? "Voir le détail" : "Masquer le détail") { Task { await basculerDetail() } }
                .disabled(envoi)
                .frame(minHeight: 44)
                .accessibilityIdentifier("facture-detail-\(f.id)")
            if let d = detail {
                ForEach(Array(d.lignes.enumerated()), id: \.offset) { _, l in
                    Text("\(l.designation) × \(l.quantite) · \(Bourses.euros(l.totalHtCentimes)) HT").font(Academie.police(.footnote))
                }
                if let r = d.rapprochement { Text(FacturesAViser.libelleRapprochement(r)).font(Academie.police(.footnote)) }
            }
            if FacturesAViser.visable(f) {
                Button(FacturesAViser.libelleVisa(f)) { visa = true }
                    .disabled(envoi)
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("facture-visa-\(f.id)")
                Button("Ouvrir un litige") { litige = true }
                    .disabled(envoi)
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("facture-litige-\(f.id)")
            }
        }
        .alert("Bon à payer \(f.numero)", isPresented: $visa) {
            Button("Confirmer") { Task { await donnerBonAPayer() } }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("Donner le bon à payer de \(FacturesAViser.montant(f)) TTC à \(f.fournisseurNom) ? Le serveur vérifie vos droits et que vous n'avez pas déposé cette facture.")
        }
        .sheet(isPresented: $litige) {
            NavigationStack {
                Form {
                    Section("Motif (obligatoire)") {
                        TextField("Motif", text: $motif, axis: .vertical)
                            .accessibilityIdentifier("facture-litige-motif")
                    }
                }
                .navigationTitle("Litige sur \(f.numero)")
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button("Annuler") { litige = false } }
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Ouvrir") { Task { await ouvrirLitige() } }
                            .disabled(FacturesAViser.litige(motif) == nil || envoi)
                            .accessibilityIdentifier("facture-litige-ouvrir")
                    }
                }
            }
        }
    }

    private func basculerDetail() async {
        if detail != nil {
            detail = nil
            return
        }
        envoi = true
        defer { envoi = false }
        do {
            detail = try await modele.client!.detailFactureAViser(f.id)
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            termine(error.localizedDescription)
        }
    }

    private func donnerBonAPayer() async {
        await ecrire { k in _ = try await modele.client!.bonAPayerFacture(f.id, cle: k) } intention: { FacturesAViser.intention("bap", f.id) }
    }

    private func ouvrirLitige() async {
        guard let m = FacturesAViser.litige(motif) else { return }
        await ecrire { k in _ = try await modele.client!.ouvrirLitigeFacture(f.id, motif: m, cle: k) } intention: { FacturesAViser.intention("litige", f.id) }
    }

    private func ecrire(_ appel: @escaping (String) async throws -> Void, intention: () -> String) async {
        envoi = true
        defer { envoi = false }
        var retour: String?
        do {
            try await modele.cles.executer(intention()) { k in try await appel(k) }
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let msg) {
            modele.miseAJourRequise = msg
        } catch {
            retour = error.localizedDescription
        }
        visa = false
        litige = false
        termine(retour)
    }
}
#endif
