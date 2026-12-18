package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Inclusion (socle 35, IN10b) : JSON tel que le serveur le sérialise, requêtes émises, règles d'affichage. */
class InclusionIn10bTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val eleves = """[
        {"eleve_id":"e1","nom":"Durand","prenom":"Léa","classe":"5A","mesures":[{"code":"tiers_temps","libelle":"Tiers-temps"}],"lu":false,"champ_futur":1},
        {"eleve_id":"e2","nom":"Martin","prenom":"Hugo","classe":null,"mesures":[],"lu":true}]"""

    private val convocation = """[{"reunion_id":"r1","eleve_id":"e1","nom":"Durand","prenom":"Léa","nature":"ess","jour":"2027-01-12",
        "heure":"14:30:00","lieu":"Salle 12","statut":"planifiee","qualite":"famille",
        "releve":[{"decision":"mesure_ajoutee","mesure_code":"tiers_temps","mesure_libelle":"Tiers-temps"},{"decision":"orientation","mesure_code":null,"mesure_libelle":null}],
        "modele_traduit":{"id":"m1","code":"convocation_reunion","langue":"ar","version":2,"texte":"نص","valide_le":"2026-12-01T10:00:00Z"}}]"""

    @Test
    fun mes_eleves_amenages_decode_la_reponse_du_serveur() = runTest {
        val s = FauxServeur(mapOf("GET /inclusion/mes-eleves-amenages" to ReponseHttp(200, eleves)))
        val l = client(s).mesElevesAmenages()
        assertEquals(2, l.size)
        assertEquals("Léa Durand", InclusionIn10b.nomComplet(l[0]))
        assertEquals("Tiers-temps", l[0].mesures[0].libelle)
        assertFalse(l[0].lu)
        assertNull(l[1].classe)
        assertEquals(1, InclusionIn10b.aOuvrir(l))
    }

    @Test
    fun mes_convocations_sans_langue_ne_met_pas_de_parametre() = runTest {
        val s = FauxServeur(mapOf("GET /inclusion/mes-convocations" to ReponseHttp(200, "[]")))
        assertTrue(client(s).mesConvocations().isEmpty())
        assertEquals("/inclusion/mes-convocations", s.recues.single().url.removePrefix(FauxServeur.BASE))
    }

    @Test
    fun mes_convocations_decode_le_releve_et_le_modele_traduit() = runTest {
        val s = FauxServeur(mapOf("GET /inclusion/mes-convocations?langue=ar" to ReponseHttp(200, convocation)))
        val c = client(s).mesConvocations("ar").single()
        assertEquals("Équipe de suivi de la scolarisation", InclusionIn10b.libelleNature(c.nature))
        assertEquals("Prévue", InclusionIn10b.libelleStatut(c.statut))
        assertEquals("12/01/2027 à 14 h 30", InclusionIn10b.quand(c) { j -> j.split('-').reversed().joinToString("/") })
        assertEquals(listOf("Mesure ajoutée : Tiers-temps", "Orientation"), c.releve!!.map(InclusionIn10b::libelleDecision))
        assertNotNull(InclusionIn10b.traductionAffichable(c, "ar"))
        assertNull(InclusionIn10b.traductionAffichable(c, "en"), "un modèle d'une autre langue n'est pas montré")
        assertNull(InclusionIn10b.traductionAffichable(c, null), "sans langue demandée, la langue de l'établissement")
    }

    @Test
    fun convocation_sans_heure_ni_releve_ni_modele() = runTest {
        val s = FauxServeur(mapOf("GET /inclusion/mes-convocations" to ReponseHttp(200,
            """[{"reunion_id":"r2","eleve_id":"e1","nom":"D","prenom":"L","nature":"suivi","jour":"2027-02-01","statut":"annulee","qualite":"eleve"}]""")))
        val c = client(s).mesConvocations().single()
        assertNull(c.heure); assertNull(c.releve); assertNull(c.modeleTraduit)
        assertEquals("01/02/2027", InclusionIn10b.quand(c) { j -> j.split('-').reversed().joinToString("/") })
        assertEquals("Annulée", InclusionIn10b.libelleStatut(c.statut))
        assertEquals("Élève", InclusionIn10b.libelleQualite(c.qualite))
    }

    @Test
    fun la_langue_demandee_est_nulle_pour_le_francais_et_les_valeurs_mal_formees() {
        assertNull(InclusionIn10b.langueDemandee(null))
        assertNull(InclusionIn10b.langueDemandee("fr"))
        assertNull(InclusionIn10b.langueDemandee("FR"))
        assertNull(InclusionIn10b.langueDemandee(""))
        assertNull(InclusionIn10b.langueDemandee("e"))
        assertNull(InclusionIn10b.langueDemandee("en-US"))
        assertNull(InclusionIn10b.langueDemandee("a1"))
        assertEquals("ar", InclusionIn10b.langueDemandee("AR"))
        assertEquals("fil", InclusionIn10b.langueDemandee("fil"))
    }

    @Test
    fun valeurs_inconnues_rendues_telles_quelles() {
        assertEquals("nouveau", InclusionIn10b.libelleStatut("nouveau"))
        assertEquals("autre_chose", InclusionIn10b.libelleDecision(DecisionConvocation("autre_chose")))
        assertEquals("Mesure retirée", InclusionIn10b.libelleDecision(DecisionConvocation("mesure_retiree")))
    }

    @Test
    fun aucun_chemin_du_lot_ne_passe_par_le_cache_hors_ligne() {
        assertTrue("/inclusion/mes-eleves-amenages".startsWith(Inclusion.PREFIXE_CHEMINS))
        assertTrue("/inclusion/mes-convocations?langue=ar".startsWith(Inclusion.PREFIXE_CHEMINS))
    }
}
