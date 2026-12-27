#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranPrelevements = EcranDeclare(.prelevements) { EcranPrelevements(modele: $0.modele) }

/// Prélèvements (socle 25), miroir de `Prelevements.kt` : mes mandats (IBAN masqué), signature par passkey après lecture du
/// texte exact, et les annonces reçues avant chaque prélèvement. Créer un mandat, changer de compte ou révoquer reste sur le
/// web (D-003). Rien en cache hors ligne (données financières).
struct EcranPrelevements: View {
    let modele: AppModele
    @State private var version = 0

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "prelevements#\(version)", charger: {
                let c = modele.client!
                return direct((try await c.mesMandats(), try await c.mesPrenotifications(), try await c.mesIncidentsPrelevement(), (try? await c.mesCreditsFamille()) ?? [], (try? await c.mesPlansPaiement()) ?? []))
            }) { donnees, _ in
                let (mandats, annonces, incidents, credits, plans) = donnees
                let n = Prelevements.aSigner(mandats)
                if n > 0 { Text("\(n) mandat(s) à signer.").foregroundStyle(.red) }
                Section("Mes mandats") {
                    let vivants = Prelevements.vivants(mandats)
                    if vivants.isEmpty { Text("Aucun mandat de prélèvement. La création se fait sur le site web.") }
                    ForEach(vivants) { m in
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Mandat \(m.rum)").font(Academie.police(.headline))
                            Text("\(Prelevements.libelleStatut(m.statut)) — \(Prelevements.libelleOrigine(m.origine))")
                            Text("Compte \(m.ibanMasque) (\(m.titulaire))").font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                            if m.aResigner { Text("Ce mandat reste valable ; signez-le en ligne pour en conserver la preuve.").font(Academie.police(.subheadline)) }
                            if Prelevements.asigner(m) {
                                NavigationLink("Lire et signer") { SignatureMandat(modele: modele, m: m) { version += 1 } }
                            }
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
                if !incidents.isEmpty {
                    Section("Incidents de prélèvement") {
                        ForEach(incidents) { i in
                            VStack(alignment: .leading, spacing: 2) {
                                Text("\(Prelevements.libelleIncident(i.nature)) — \(Prelevements.euros(i.montantCentimes))").font(Academie.police(.headline))
                                Text(i.explication)
                                Text(Prelevements.libelleSuite(i.suite)).font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                            }
                            .accessibilityElement(children: .combine)
                        }
                    }
                }
                if !credits.isEmpty {
                    Section("Mes crédits") {
                        ForEach(credits) { c in
                            VStack(alignment: .leading, spacing: 2) {
                                Text("\(Prelevements.euros(c.resteCentimes)) — \(c.libelleOrigine)").font(Academie.police(.headline))
                                ForEach(c.remboursements) { r in
                                    Text("Remboursement de \(Prelevements.euros(r.montantCentimes)) : \(Prelevements.libelleRemboursement(r.statut))").font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                                }
                                if c.resteCentimes > 0 { Text("Pour imputer ce crédit sur une pièce ou demander son remboursement, rendez-vous sur le site web.") }
                            }
                            .accessibilityElement(children: .combine)
                        }
                    }
                }
                if !Prelevements.plansVisibles(plans).isEmpty {
                    Section("Mon plan de paiement") {
                        ForEach(Prelevements.plansVisibles(plans)) { p in
                            VStack(alignment: .leading, spacing: 2) {
                                Text("\(Prelevements.euros(p.totalCentimes)) en \(p.nbEcheances) mensualités — \(p.foyer)").font(Academie.police(.headline))
                                Text(Prelevements.libellePlan(p.statut))
                                ForEach(p.echeances) { e in
                                    Text("\(e.dateEcheance) : \(Prelevements.euros(e.montantCentimes))").font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                                }
                            }
                            .accessibilityElement(children: .combine)
                        }
                    }
                }
                Section("Prélèvements annoncés") {
                    let actives = Prelevements.actives(annonces)
                    if actives.isEmpty { Text("Aucun prélèvement annoncé pour le moment.") }
                    ForEach(actives) { p in
                        VStack(alignment: .leading, spacing: 2) {
                            Text("\(Prelevements.libelleNature(p.nature)) — \(Prelevements.euros(Prelevements.total(p)))").font(Academie.police(.headline))
                            ForEach(p.echeances) { Text(Prelevements.ligne($0)).font(Academie.police(.subheadline)) }
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
            }
        }
        .navigationTitle("Prélèvements")
        .masqueSiCapture()
    }
}

private struct SignatureMandat: View {
    let modele: AppModele
    let m: Mandat
    let fini: () -> Void
    @State private var defi: DefiMandat?
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var resultat: String?

    var body: some View {
        Form {
            Section { Text("Compte \(m.ibanMasque) (\(m.titulaire))") }
            if let r = resultat {
                Section { Text(r).font(Academie.police(.headline)).accessibilityAddTraits(.updatesFrequently) }
            } else if let d = defi {
                Section { Text(d.texte) }
                Section {
                    if let e = erreur { MessageErreur(texte: e) }
                    Button("Signer avec ma passkey") { confirmer = true }.disabled(envoi)
                }
            } else {
                Section {
                    Text("Vous allez lire l'autorisation de prélèvement, puis la signer avec votre passkey.")
                    if let e = erreur { MessageErreur(texte: e) }
                    Button("Lire l'autorisation") { Task { await lire() } }.disabled(envoi)
                }
            }
        }
        .navigationTitle("Mandat \(m.rum)")
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
        .confirmationDialog("Signer ce mandat ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Signer") { Task { await signer() } }
        } message: { Text("Vous autorisez les prélèvements sur le compte \(m.ibanMasque). Vous pourrez le révoquer à tout moment sur le site web.") }
    }

    @MainActor
    private func lire() async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do { defi = try await modele.client!.defiMandat(m.id) } catch { traiter(error) }
    }

    @MainActor
    private func signer() async {
        guard let d = defi else { return }
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            let credential = try await modele.signerDefi(d.options)
            _ = try await modele.cles.executer(Prelevements.intentionSigner(m.id, d.defiId)) { (k: String) async throws -> Mandat in
                try await modele.client!.signerMandat(m.id, defiId: d.defiId, credential: credential, cle: k)
            }
            resultat = "Mandat signé. Une preuve est conservée."
            fini()
        } catch { traiter(error) }
    }

    private func traiter(_ e: Error) {
        switch e {
        case ErreurApi.nonAuthentifie: modele.sessionPerdue()
        case ErreurApi.appliTropAncienne(let m): modele.miseAJourRequise = m
        case ErreurApi.horsLigne: erreur = Prelevements.messageCoupure
        default: erreur = e.localizedDescription
        }
    }
}
#endif
