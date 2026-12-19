package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Mes factures, côté famille (socle 24, lecture seule). */
class FacturesFamilleTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private val espace = """{"comptes":[{"foyer_id":"f1","foyer":"Famille Durand","mode_paiement":"prelevement","solde_centimes":123450,"credit_centimes":0,
      "factures":[
        {"id":"a","numero":"F-2026-0002","type_piece":"facture","origine":null,"statut":"emise","foyer_id":"f1","foyer":"Famille Durand","libelle":"Scolarité T2","annee_scolaire":"2026-2027","total_centimes":150000,"regle_centimes":26550,"reste_centimes":123450,"facture_origine_id":null,"created_at":"2026-01-01T00:00:00Z","emise_at":null},
        {"id":"b","numero":"F-2026-0003","type_piece":"facture","statut":"brouillon","libelle":"Brouillon","total_centimes":100,"regle_centimes":0,"reste_centimes":100},
        {"id":"c","numero":"F-2026-0001","type_piece":"avoir","statut":"emise","libelle":"Avoir cantine","total_centimes":5000,"regle_centimes":0,"reste_centimes":0}],
      "echeances":[
        {"facture_id":"a","facture_numero":"F-2026-0002","echeance":{"id":"e2","rang":2,"libelle":"Échéance 2","date_echeance":"2026-03-05","montant_centimes":75000,"couvert_centimes":0,"etat":"a_venir","prelevement":"prevu"}},
        {"facture_id":"a","facture_numero":"F-2026-0002","echeance":{"id":"e1","rang":1,"libelle":"Échéance 1","date_echeance":"2026-02-05","montant_centimes":75000,"couvert_centimes":26550,"etat":"en_retard","prelevement":null}},
        {"facture_id":"a","facture_numero":"F-2026-0002","echeance":{"id":"e0","rang":0,"libelle":"Acompte","date_echeance":"2026-01-05","montant_centimes":10000,"couvert_centimes":10000,"etat":"payee","prelevement":"execute"}}],
      "mandats":[{"id":"m","rum":"RUM1","iban_masque":"FR76 **** 1234","titulaire":"M. Durand","statut":"actif","signe_at":"2026-01-01T00:00:00Z"}]}],
      "paiement_en_ligne":null}"""

    @Test
    fun module_pour_la_famille_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_FACTURES))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(MODULE_FACTURES))
    }

    @Test
    fun montants_et_libelles() {
        assertEquals("1 234,50 €", FacturesFamille.euros(123450))
        assertEquals("0,05 €", FacturesFamille.euros(5))
        assertEquals("-12,00 €", FacturesFamille.euros(-1200))
        assertEquals("05/03/2026", FacturesFamille.date("2026-03-05"))
    }

    @Test
    fun lecture_du_compte() = runTest {
        val s = FauxServeur(mapOf("GET /finances/famille" to ReponseHttp(200, espace)))
        val c = client(s).financesFamille().comptes.single()
        assertEquals("Reste à payer : 1 234,50 €", FacturesFamille.solde(c))
        // Le brouillon n'est pas montré ; les plus récents d'abord.
        assertEquals(listOf("F-2026-0002", "F-2026-0001"), FacturesFamille.visibles(c.factures).map { it.numero })
        assertEquals("À régler · reste 1 234,50 € sur 1 500,00 €", FacturesFamille.detailFacture(c.factures[0]))
        assertEquals("Avoir émis · 50,00 €", FacturesFamille.detailFacture(c.factures[2]))
        // Les échéances payées sont écartées ; par date.
        val p = FacturesFamille.prochaines(c)
        assertEquals(listOf("Échéance 1", "Échéance 2"), p.map { it.echeance.libelle })
        assertEquals("En retard · 484,50 € à régler", FacturesFamille.detailEcheance(p[0]))
        assertEquals("À venir · 750,00 € à régler · Prélèvement prévu", FacturesFamille.detailEcheance(p[1]))
    }

    @Test
    fun compte_a_jour_et_credit() {
        assertEquals("Compte à jour", FacturesFamille.solde(CompteFamille()))
        assertEquals("Crédit en votre faveur : 20,00 €", FacturesFamille.solde(CompteFamille(creditCentimes = 2000)))
    }

    @Test
    fun recus_de_paiement_d_une_annee_scolaire() = runTest {
        val c = client(FauxServeur(mapOf("GET /finances/famille" to ReponseHttp(200, espace)))).financesFamille().comptes.single()
        // Le brouillon et les années mal formées n'ouvrent rien ; la plus récente d'abord.
        assertEquals(listOf("2026-2027"), FacturesFamille.anneesProposees(c))
        assertEquals("2026-09-01" to "2027-08-31", FacturesFamille.periode("2026-2027"))
        assertEquals(null, FacturesFamille.periode("2026-2028"))
        val chemin = FacturesFamille.cheminPaiements("f1", "2026-09-01", "2027-08-31")
        val corps = """{"foyer_id":"f1","foyer":"Famille Durand","du":"2026-09-01","au":"2027-08-31","total_centimes":30000,
          "paiements":[{"id":"p1","date":"2026-10-03","facture_numero":"F-2026-0002","libelle":"Scolarité T1","moyen":"cheque","montant_centimes":30000}]}"""
        val s = FauxServeur(mapOf("GET $chemin" to ReponseHttp(200, corps)))
        val p = client(s).paiementsFamille("f1", "2026-2027")
        assertEquals(30000, p.totalCentimes)
        assertEquals("Chèque · Scolarité T1", FacturesFamille.detailPaiement(p.paiements.single()))
        assertEquals("Autre moyen", FacturesFamille.libelleMoyen("inconnu"))
    }
}
