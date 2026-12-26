package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Prélèvements SEPA de la famille (socle 25, P2 et P3a) : décodage du JSON serveur, règles d'écran, corps de signature. */
class PrelevementsTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val mandats = """[
      {"id":"m1","foyer_id":"f1","rum":"FR12ZZZ-27-1","statut":"en_attente_signature","origine":"electronique","version":1,"iban_masque":"FR76 •••• 0189","titulaire":"E. Dupont","avenant_en_attente":false,"ne_sert_plus":false,"a_resigner":false,"preuve_disponible":false,"champ_futur":1},
      {"id":"m2","rum":"FR12ZZZ-26-4","statut":"actif","origine":"papier","version":2,"iban_masque":"FR14 •••• 2606","titulaire":"E. Dupont","avenant_en_attente":true},
      {"id":"m3","rum":"X","statut":"revoke","origine":"historique","iban_masque":"FR14 •••• 0000","titulaire":"Z"}]"""

    private val annonces = """[{"id":"p1","foyer_id":"f1","foyer":"Famille Dupont","rum":"FR12ZZZ-26-4","nature":"specifique","delai_jours":14,
      "echeances":[{"echeance_id":"x","facture_numero":"F-2027-014","libelle":"Scolarité","montant_centimes":40000,"date_prevue":"2027-04-05"},
                   {"echeance_id":"y","facture_numero":"F-2027-014","libelle":"Cantine","montant_centimes":12345,"date_prevue":"2027-04-05"}],
      "remise_prouvee_le":"2027-02-10T10:00:00Z","annulee_le":null,"statut":"remise_prouvee"},
      {"id":"p2","foyer":"Famille Dupont","rum":"R","nature":"annuelle","echeances":[],"annulee_le":"2027-02-11T10:00:00Z","statut":"annulee"}]"""

    @Test
    fun module_pour_la_famille_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_PRELEVEMENTS))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MODULE_PRELEVEMENTS))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("facturation.gerer", "etablissement"))).contient(MODULE_PRELEVEMENTS))
        assertEquals(Module.PROFIL, Capacites.espacePour(me("parent"), emptyList()).modules.last())
    }

    @Test
    fun decode_mandats_et_regles() = runTest {
        val s = FauxServeur(mapOf("GET /paiements/mandats" to ReponseHttp(200, mandats)))
        val l = client(s).mesMandats()
        assertEquals(3, l.size)
        assertEquals("FR76 •••• 0189", l[0].ibanMasque)
        assertTrue(Prelevements.asigner(l[0]))
        assertTrue(Prelevements.asigner(l[1]), "un avenant attend la signature")
        assertFalse(Prelevements.asigner(l[2]))
        assertEquals(2, Prelevements.aSigner(l))
        assertEquals(listOf("m1", "m2"), Prelevements.vivants(l).map { it.id })
        assertEquals("À signer", Prelevements.libelleStatut(l[0].statut))
        assertEquals("Inconnu", Prelevements.libelleStatut("?"))
        assertEquals("mandat papier", Prelevements.libelleOrigine("papier"))
    }

    @Test
    fun decode_annonces_et_montants() = runTest {
        val s = FauxServeur(mapOf("GET /paiements/prenotifications" to ReponseHttp(200, annonces)))
        val l = client(s).mesPrenotifications()
        assertEquals(listOf("p1"), Prelevements.actives(l).map { it.id })
        assertEquals(52_345L, Prelevements.total(l[0]))
        assertEquals("523,45 €", Prelevements.euros(52_345))
        assertEquals("1 234,56 €", Prelevements.euros(123_456))
        assertEquals("-0,05 €", Prelevements.euros(-5))
        assertEquals("F-2027-014 — Scolarité : 400,00 € le 05/04/2027", Prelevements.ligne(l[0].echeances[0]))
        assertEquals("Annonce spécifique", Prelevements.libelleNature(l[0].nature))
        assertEquals("Annonce annuelle", Prelevements.libelleNature(l[1].nature))
    }

    @Test
    fun signature_defi_puis_assertion() = runTest {
        val defi = """{"defi_id":"d1","options":{"publicKey":{"challenge":"Y2hhbGxlbmdl","rpId":"scolia.fr"}},"texte":"J'autorise l'établissement…","texte_sha256":"ab","intention":"mandat"}"""
        val s = FauxServeur(
            mapOf(
                "POST /paiements/mandats/m1/signature/demarrage" to ReponseHttp(200, defi),
                "POST /paiements/mandats/m1/signature" to ReponseHttp(200, """{"id":"m1","rum":"R","statut":"actif","origine":"electronique","version":1,"iban_masque":"FR76 •••• 0189","titulaire":"E"}"""),
            ),
        )
        val c = client(s)
        val d = c.defiMandat("m1")
        assertEquals("J'autorise l'établissement…", d.texte)
        val credential = PasskeyPont.assertionPourServeur("""{"id":"aWQx","rawId":"aWQx","type":"public-key","response":{"authenticatorData":"YXV0aA","clientDataJSON":"Y2xpZW50","signature":"c2ln"}}""")
        val m = c.signerMandat("m1", SignerMandatBody(d.defiId, credential), cle = "k1")
        assertEquals("actif", m.statut)
        val envoye = s.recues.last()
        assertEquals("k1", envoye.entetes.entries.firstOrNull { it.key.equals("Idempotency-Key", true) }?.value)
        val corps = kotlinx.serialization.json.Json.parseToJsonElement(envoye.corps!!).jsonObject
        assertEquals("d1", corps["defi_id"]!!.jsonPrimitive.content)
        assertTrue(corps["credential"]!!.jsonObject.containsKey("response"))
        assertEquals("mandat-signature:m1:d1", Prelevements.intentionSigner("m1", "d1"))
    }

    @Test
    fun decode_incidents_et_regles() = runTest {
        val json = """[{"id":"i1","numero":3,"type_rtransaction":"reject","foyer_id":"f1","foyer":"Famille Dupont","montant_centimes":10000,"date_reglement":"2027-03-05",
          "libelle_motif":"Provision insuffisante","explication":"Le prélèvement de 100,00 € a été rejeté.","suite":"representation","mandat_suspendu":false,"saisi_le":"2027-03-06T10:00:00Z","champ_futur":1},
          {"id":"i2","numero":4,"type_rtransaction":"refund","montant_centimes":500,"date_reglement":"2027-03-05","libelle_motif":"Contestation","explication":"Remboursé.","suite":"echeance_rouverte","mandat_suspendu":true}]"""
        val s = FauxServeur(mapOf("GET /paiements/mes-incidents" to ReponseHttp(200, json)))
        val l = client(s).mesIncidentsPrelevement()
        assertEquals(2, l.size)
        assertEquals("Provision insuffisante", l[0].libelleMotif)
        assertEquals("Prélèvement rejeté", Prelevements.libelleIncident(l[0].nature))
        assertEquals("Prélèvement remboursé", Prelevements.libelleIncident(l[1].nature))
        assertEquals("L'échéance sera annoncée de nouveau.", Prelevements.libelleSuite(l[0].suite))
        assertEquals(1, Prelevements.aRegler(l))
        assertTrue(l[1].mandatSuspendu)
    }

    @Test
    fun decode_credits_famille_et_libelles() = runTest {
        val json = """[{"id":"c1","foyer_id":"f1","foyer":"Famille Dupont","libelle_origine":"Trop-perçu","reste_centimes":2000,"cree_le":"2027-03-06T10:00:00Z","iban_masque":"FR76 **** 2606",
          "remboursements":[{"id":"r1","montant_centimes":4000,"mode":"virement","statut":"attente_seconde_validation","demande_le":"2027-03-06T10:00:00Z","execute_le":null,"champ_futur":1}]},
          {"id":"c2","foyer":"Famille Dupont","libelle_origine":"Caution","reste_centimes":500,"remboursements":[]}]"""
        val s = FauxServeur(mapOf("GET /paiements/mes-credits" to ReponseHttp(200, json)))
        val l = client(s).mesCreditsFamille()
        assertEquals(2, l.size)
        assertEquals("FR76 **** 2606", l[0].ibanMasque)
        assertEquals(2500L, Prelevements.totalCredits(l))
        assertEquals("Demande reçue, en cours de validation", Prelevements.libelleRemboursement(l[0].remboursements[0].statut))
        assertEquals("Effectué", Prelevements.libelleRemboursement("execute"))
        assertEquals("Refusé par la banque : le montant est de nouveau disponible", Prelevements.libelleRemboursement("rejete"))
        assertTrue(!Prelevements.libelleRemboursement("attente_seconde_validation").contains("seconde"))
    }

    @Test
    fun decode_plans_famille_et_libelles() = runTest {
        val json = """[{"id":"p1","numero":1,"foyer_id":"f1","foyer":"Famille Dupont","origine":"comptabilite","statut":"propose","total_centimes":30000,"nb_echeances":3,
          "texte":"Texte du plan","texte_sha256":"abc","cree_le":"2027-03-06T10:00:00Z","echeances":[{"rang":1,"date_echeance":"2027-04-05","montant_centimes":10000,"manquee_le":null,"champ_futur":1}]},
          {"id":"p2","foyer":"Famille Dupont","statut":"refuse","total_centimes":100,"nb_echeances":2,"echeances":[]}]"""
        val s = FauxServeur(mapOf("GET /paiements/mes-plans" to ReponseHttp(200, json)))
        val l = client(s).mesPlansPaiement()
        assertEquals(2, l.size)
        assertEquals(3, l[0].nbEcheances)
        assertEquals(10000L, l[0].echeances[0].montantCentimes)
        assertEquals(1, Prelevements.plansVisibles(l).size)
        assertTrue(!Prelevements.libellePlan("revocation_proposee").contains("révoc"))
        assertTrue(Prelevements.libellePlan("propose").contains("signez"))
    }
}
