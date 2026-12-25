package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Comptabilité CG3 : demandes d'achat sur mobile. */
class DemandesAchatTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)
    private fun d(etat: String, depassement: Boolean = false) = DemandeAchat("1", "DA-1", "Papier", etat, 12000, "responsable", depassement)

    @Test
    fun module_pour_qui_demande_ou_valide() {
        assertTrue(Capacites.espacePour(me("prof"), listOf(Droit("achats.demander", "etablissement"))).contient(DemandesAchat.MODULE))
        assertTrue(Capacites.espacePour(me("direction"), listOf(Droit("achats.valider", "etablissement"))).contient(DemandesAchat.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("discipline.observer", "mes_classes"))).contient(DemandesAchat.MODULE))
        assertFalse(Capacites.espacePour(me("eleve"), listOf(Droit("achats.demander", "etablissement"))).contient(DemandesAchat.MODULE))
    }

    @Test
    fun montants_en_centimes() {
        assertEquals(1250L, DemandesAchat.centimes("12,5"))
        assertEquals(1250L, DemandesAchat.centimes(" 12.50 "))
        assertEquals(500L, DemandesAchat.centimes("5"))
        assertNull(DemandesAchat.centimes("12,345"))
        assertNull(DemandesAchat.centimes("-3"))
        assertNull(DemandesAchat.centimes("abc"))
        assertEquals("12,50 €", DemandesAchat.euros(1250))
        assertEquals("0,05 €", DemandesAchat.euros(5))
        assertEquals("-3,20 €", DemandesAchat.euros(-320))
    }

    @Test
    fun saisie_validee_avant_envoi() {
        val b = assertNotNull(DemandesAchat.corps(" Papier ", "Ramette A4", "20", "5,00", " ", "Secrétariat", "", "FOURNITURES"))
        assertEquals("Papier", b.objet)
        assertNull(b.fournisseurSuggere)
        assertEquals("Secrétariat", b.lieuLivraison)
        assertEquals(listOf(LigneDemandeAchatBody("Ramette A4", 20, 500, "FOURNITURES")), b.lignes)
        assertNull(DemandesAchat.corps("", "x", "1", "1", "", "", "", "C"))
        assertNull(DemandesAchat.corps("o", "", "1", "1", "", "", "", "C"))
        assertNull(DemandesAchat.corps("o", "x", "0", "1", "", "", "", "C"))
        assertNull(DemandesAchat.corps("o", "x", "10000", "1", "", "", "", "C"))
        assertNull(DemandesAchat.corps("o", "x", "1", "0", "", "", "", "C"))
        assertNull(DemandesAchat.corps("o".repeat(201), "x", "1", "1", "", "", "", "C"))
        assertNull(DemandesAchat.corps("o", "x", "1", "1", "", "", "", null))
        assertNull(DemandesAchat.corps("o", "x", "1", "1", "f".repeat(161), "", "", "C"))
        assertNull(DemandesAchat.corps("o", "x", "1", "1", "", "l".repeat(121), "", "C"))
        assertNotNull(DemandesAchat.corps("o", "x", "1", "1", "f".repeat(160), "l".repeat(120), "j".repeat(500), "C"))
    }

    @Test
    fun etats_ordre_et_gestes_permis() {
        val l = DemandesAchat.ordonner(listOf(d("validee"), d("soumise"), d("brouillon"), d("a_completer")))
        assertEquals(listOf("a_completer", "brouillon", "soumise", "validee"), l.map { it.etat })
        assertTrue(DemandesAchat.soumettable(d("brouillon")))
        assertTrue(DemandesAchat.soumettable(d("a_completer")))
        assertFalse(DemandesAchat.soumettable(d("soumise")))
        assertTrue(DemandesAchat.annulable(d("soumise")))
        assertFalse(DemandesAchat.annulable(d("validee")))
        assertTrue(DemandesAchat.decidable(d("soumise")))
        assertFalse(DemandesAchat.decidable(d("brouillon")))
        assertEquals("En attente de validation · 120,00 € TTC · chez le responsable · dépasse le disponible", DemandesAchat.detail(d("soumise", true)))
        assertFalse(DemandesAchat.motifRecevable("  "))
        assertTrue(DemandesAchat.motifRecevable("Hors budget"))
        assertFalse(DemandesAchat.motifRecevable("m".repeat(301)))
        val ctl = ControleAchat(depassement = true)
        assertFalse(DemandesAchat.motifObligatoireValider(d("soumise", true), ctl))
        assertTrue(DemandesAchat.motifObligatoireValider(d("soumise", true).copy(etapeAttendue = "direction"), ctl))
        assertEquals(listOf("A"), DemandesAchat.categoriesChoisissables(listOf(CategorieAchat("1", "A", "a"), CategorieAchat("2", "B", "b", false))).map { it.code })
    }

    @Test
    fun alertes_du_controle() {
        val c = ControleAchat(
            disponibles = listOf(DisponibleCompteAchat("606400", "Fournitures", true, -2000), DisponibleCompteAchat("215", "Matériel", false, -5)),
            depassement = true,
            doublonProbable = "DA-0009",
            devisRequis = true,
            devisFournis = 1,
            seuilDevisCentimes = 150000,
            niveauRequis = "direction",
        )
        val a = DemandesAchat.alertes(c)
        assertEquals(4, a.size)
        assertTrue(a[0].contains("606400 -20,00 €") && !a[0].contains("215"))
        assertTrue(a[1].contains("DA-0009"))
        assertTrue(a[2].contains("1 fourni"))
        assertEquals(emptyList(), DemandesAchat.alertes(ControleAchat()))
    }

    @Test
    fun requetes_et_cles() = runTest {
        val vide = """{"demande":{"id":"1","numero":"DA-1","objet":"o","etat":"soumise"}}"""
        val s = FauxServeur(
            mapOf(
                "POST /comptabilite/achats/demandes/1/soumettre" to ReponseHttp(200, vide),
                "POST /comptabilite/achats/demandes/1/refuser" to ReponseHttp(200, vide),
                "POST /comptabilite/achats/demandes/1/valider" to ReponseHttp(200, vide),
            ),
        )
        val c = client(s)
        c.soumettreDemandeAchat("1", "k1")
        c.refuserDemandeAchat("1", " Hors budget ", "k2")
        c.validerDemandeAchat("1", null, "k3")
        assertEquals("{}", s.recues[0].corps)
        assertEquals("k1", s.recues[0].entetes["Idempotency-Key"])
        assertEquals("""{"motif":"Hors budget"}""", s.recues[1].corps)
        assertEquals("k2", s.recues[1].entetes["Idempotency-Key"])
        assertEquals("{}", s.recues[2].corps)
        assertTrue(DemandesAchat.intention("refuser", "1", "a") != DemandesAchat.intention("refuser", "1", "b"))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        val corps = CreerDemandeAchatBody("Papier", null, null, null, listOf(LigneDemandeAchatBody("Ramette", 20, 500, "FOURNITURES")))
        ContratModule.verifier(
            "demandes_achat",
            mapOf(
                "mes_demandes" to { c -> c.demandesAchat("mes") },
                "detail" to { c -> c.demandeAchat("00000000-0000-0000-0000-000000000001") },
                "creer" to { c -> c.creerDemandeAchat(corps) },
                "categories" to { c -> c.categoriesAchat() },
                "valider" to { c -> c.validerDemandeAchat("00000000-0000-0000-0000-000000000001") },
            ),
        )
    }
}
