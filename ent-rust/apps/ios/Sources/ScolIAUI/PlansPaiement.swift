#if os(iOS)
import ScolIACore
import SwiftUI

let ecranPlansPaiement = EcranDeclare(.plansPaiement) { EcranPlansPaiement(modele: $0.modele) }

// « Plan de paiement » (socle 25, P6b, famille), miroir de `PlansPaiement.kt` (Android) : demander un paiement en mensualités, lire
// le texte exact d'un plan proposé, le signer (empreinte du texte lu) ou le refuser. Le serveur juge tout (payeur du foyer, montant,
// échéancier). Rien en cache hors ligne.

private struct PlansLus {
    let plans: [PlanApurement]
    let foyers: [AccordCredit]
}

private enum GestePlan: Identifiable {
    case signer(PlanApurement)
    case refuser(PlanApurement)
    var id: String {
        switch self {
        case .signer(let p): return "signer-\(p.id)"
        case .refuser(let p): return "refuser-\(p.id)"
        }
    }
}

struct EcranPlansPaiement: View {
    let modele: AppModele
    @State private var geste: GestePlan?
    @State private var envoi = false
    @State private var message: String?
    @State private var erreur: String?
    @State private var foyer: String?
    @State private var nb = ""
    @State private var premiere = ""

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "plans-paiement", charger: {
                let client = modele.client!
                let foyers: [AccordCredit]
                do { foyers = try await client.mesAccordsCredit() } catch ErreurApi.interdit { foyers = [] }
                return Lecture(valeur: PlansLus(plans: PlansPaiement.visibles(try await client.mesPlansApurement()), foyers: foyers), horsLigne: false, horodatage: Date())
            }) { lus, recharger in
                Group {
                    Section {
                        if let e = erreur { MessageErreur(texte: e) }
                        if let m = message { Text(m) }
                        if lus.plans.isEmpty { Text(PlansPaiement.aucun) }
                    }
                    ForEach(lus.plans) { p in
                        Section("\(FacturesFamille.euros(p.totalCentimes)) en \(p.nbEcheances) mensualités — \(p.foyer)") {
                            Text(PlansPaiement.libelleStatut(p.statut))
                            ForEach(p.echeances, id: \.rang) { e in Text("\(e.dateEcheance) : \(FacturesFamille.euros(e.montantCentimes))").font(.callout) }
                            if PlansPaiement.aSigner(p) {
                                Text(p.texte).font(.callout)
                                Text(PlansPaiement.mentionSignature).font(.footnote)
                                Button("Je signe ce plan") { geste = .signer(p) }.disabled(envoi)
                                Button("Je refuse", role: .destructive) { geste = .refuser(p) }.disabled(envoi)
                            }
                        }
                    }
                    if !lus.foyers.isEmpty {
                        Section("Demander un plan") {
                            Text(PlansPaiement.mentionDemande).font(.footnote)
                            if lus.foyers.count > 1 {
                                Picker("Foyer", selection: Binding(get: { foyer ?? lus.foyers[0].foyerId }, set: { foyer = $0 })) {
                                    ForEach(lus.foyers) { Text($0.foyer).tag($0.foyerId) }
                                }
                            }
                            TextField("Nombre de mensualités (\(PlansPaiement.mensualitesMin) à \(PlansPaiement.mensualitesMax))", text: $nb).keyboardType(.numberPad)
                            TextField("Première mensualité (AAAA-MM-JJ)", text: $premiere).textInputAutocapitalization(.never).autocorrectionDisabled()
                            let saisie = PlansPaiement.saisie(foyerId: foyer ?? lus.foyers.first?.foyerId, nb: nb, premiere: premiere)
                            Button("Demander un plan") {
                                if let s = saisie {
                                    Task {
                                        await agir(PlansPaiement.demandee, recharger) {
                                            _ = try await modele.cles.executer(PlansPaiement.intention("demander", "\(s.foyerId):\(s.nbEcheances):\(s.premiereEcheance)")) { (k: String) async throws -> PlanApurement in
                                                try await modele.client!.demanderPlan(s, cle: k)
                                            }
                                            nb = ""
                                            premiere = ""
                                        }
                                    }
                                }
                            }.disabled(envoi || saisie == nil)
                        }
                    }
                }
                .confirmationDialog(titreGeste, isPresented: Binding(get: { geste != nil }, set: { if !$0 { geste = nil } }), titleVisibility: .visible) {
                    if let g = geste {
                        switch g {
                        case .signer(let p):
                            Button("Signer") {
                                Task {
                                    await agir(PlansPaiement.signe, recharger) {
                                        _ = try await modele.cles.executer(PlansPaiement.intention("signer", p.id)) { (k: String) async throws -> PlanApurement in
                                            try await modele.client!.signerPlan(p, cle: k)
                                        }
                                    }
                                }
                            }
                        case .refuser(let p):
                            Button("Refuser", role: .destructive) {
                                Task {
                                    await agir(PlansPaiement.refuse, recharger) {
                                        _ = try await modele.cles.executer(PlansPaiement.intention("refuser", p.id)) { (k: String) async throws -> PlanApurement in
                                            try await modele.client!.refuserPlan(p.id, cle: k)
                                        }
                                    }
                                }
                            }
                        }
                    }
                } message: {
                    if case .signer = geste { Text(PlansPaiement.mentionSignature) } else { Text("Le plan sera refusé ; vous pourrez en demander un autre.") }
                }
            }
        }
        .navigationTitle("Plan de paiement")
        .masqueSiCapture()
    }

    private var titreGeste: String {
        if case .signer = geste { return "Signer ce plan ?" }
        return "Refuser ce plan ?"
    }

    @MainActor
    private func agir(_ succes: String, _ recharger: () -> Void, _ action: () async throws -> Void) async {
        envoi = true
        erreur = nil
        message = nil
        defer { envoi = false; geste = nil }
        do {
            try await action()
            message = succes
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
#endif
