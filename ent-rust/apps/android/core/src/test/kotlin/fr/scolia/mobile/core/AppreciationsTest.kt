package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Appréciations de bulletin par cours : décodage, états, contrôle de saisie, corps envoyé, droits d'affichage, contrat. */
class AppreciationsTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, if (role == "eleve") "el1" else null, 1, "complete", "passkey", "mobile", false)

    private fun appr(etat: String, version: Int = 2, texte: String = "Bien.") =
        AppreciationBulletin("a1", "p1", "e1", "cours", "c1", texte, etat, version, false, true, "2026-12-24T10:00:00Z", texte.length, 300)

    private fun ligne(app: AppreciationBulletin? = null, ouverte: Boolean = true, autre: Boolean = false, m: Long? = 14250) =
        LigneSerieAppreciation("e1", "Martin", "Léa", m, 4, "ouverte", ouverte, app, autre)

    private fun serie(vararg l: LigneSerieAppreciation, peut: Boolean = true) = SerieAppreciations("c1", "p1", "Maths 3e A", peut, 300, l.toList())

    private val brut = """{"cours_id":"c1","periode_id":"p1","libelle":"Maths 3e A","peut_saisir":true,"limite":300,"eleves":[
      {"eleve_id":"e1","nom":"Martin","prenom":"Léa","moyenne_m":14250,"nb_comptees":4,"etat_periode":"ouverte","saisie_ouverte":true,
       "appreciation":{"id":"a1","periode_id":"p1","eleve_id":"e1","type":"cours","cours_id":"c1","texte":"Bien.","etat":"validee","version":3,"aide_ia":false,"de_moi":true,"maj_le":"2026-12-24T10:00:00Z","longueur":5,"limite":300},
       "brouillon_d_un_autre":false,"controles":[{"code":"identique","message":"Même texte qu'un autre élève."}]},
      {"eleve_id":"e2","nom":"Petit","prenom":"Tom","moyenne_m":null,"nb_comptees":0,"saisie_ouverte":false,"appreciation":null,"brouillon_d_un_autre":true,"controles":[]}]}"""

    @Test
    fun lecture_et_etats() = runTest {
        val s = FauxServeur(mapOf("GET /eva/v6/cours/c1/serie?periode_id=p1" to ReponseHttp(200, brut)))
        val r = client(s).serieAppreciations("c1", "p1")
        assertEquals("Validée", Appreciations.libelleEtat(r.eleves[0]))
        assertEquals("Brouillon d'un collègue", Appreciations.libelleEtat(r.eleves[1]))
        assertEquals("Sans appréciation", Appreciations.libelleEtat(ligne()))
        assertEquals("Brouillon", Appreciations.libelleEtat(ligne(appr("brouillon"))))
        assertEquals("14,25", Appreciations.moyenne(r.eleves[0]))
        assertEquals("—", Appreciations.moyenne(r.eleves[1]))
        assertEquals("Léa Martin", Appreciations.nomComplet(r.eleves[0]))
        assertEquals("1 appréciation validée sur 2.", Appreciations.resume(r))
        assertEquals("Aucun élève dans ce cours sur la période.", Appreciations.resume(serie()))
        assertTrue(Appreciations.peutEcrire(r, r.eleves[0]))
        assertFalse(Appreciations.peutEcrire(r, r.eleves[1]))
        assertFalse(Appreciations.peutEcrire(serie(ligne(), peut = false), ligne()))
        assertEquals("Même texte qu'un autre élève.", r.eleves[0].controles.single().message)
    }

    @Test
    fun controle_de_saisie_et_limite() {
        assertEquals(Appreciations.TEXTE_REQUIS, Appreciations.erreur("  \n ", 300))
        assertNull(Appreciations.erreur("Bon trimestre.", 300))
        assertEquals("Au plus 10 caractères (11 saisis).", Appreciations.erreur("12345678901", 10))
        assertNull(Appreciations.erreur("x".repeat(500), 0))  // pas de limite connue : le serveur juge
        assertEquals(300, Appreciations.limite(serie(), ligne()))
        assertEquals(250, Appreciations.limite(serie(), ligne(appr("brouillon").copy(limite = 250))))
        assertEquals("Bien.", Appreciations.texteInitial(ligne(appr("brouillon"))))
        assertEquals("", Appreciations.texteInitial(ligne()))
    }

    @Test
    fun saisir_envoie_le_bon_corps() = runTest {
        val rep = """{"appreciation":{"id":"a1","etat":"validee","version":3},"controles":[]}"""
        val s = FauxServeur(mapOf("POST /eva/v6/appreciations" to ReponseHttp(200, rep)))
        val c = Appreciations.corps(serie(ligne(appr("brouillon", version = 2))), ligne(appr("brouillon", version = 2)), "  Bon travail. \r\n", true)
        val r = client(s).saisirAppreciation(c, "k1")
        assertEquals(
            """{"periode_id":"p1","eleve_id":"e1","type":"cours","cours_id":"c1","texte":"Bon travail.","valider":true,"version_attendue":2}""",
            s.recues.last().corps,
        )
        assertEquals("Appréciation validée.", Appreciations.libelleEnregistree(r))
        assertEquals("Brouillon enregistré.", Appreciations.libelleEnregistree(AppreciationEnregistree(appr("brouillon"))))
        // première saisie : pas de version attendue
        assertNull(Appreciations.corps(serie(ligne()), ligne(), "Texte", false).versionAttendue)
    }

    @Test
    fun intention_suit_la_saisie() {
        val a = Appreciations.corps(serie(ligne()), ligne(), "Texte", false)
        val b = Appreciations.corps(serie(ligne()), ligne(), "Autre texte", false)
        val c = Appreciations.corps(serie(ligne()), ligne(), "Texte", true)
        assertFalse(Appreciations.intention(a) == Appreciations.intention(b))
        assertFalse(Appreciations.intention(a) == Appreciations.intention(c))
        assertEquals(Appreciations.intention(a), Appreciations.intention(a.copy()))
        assertTrue(Appreciations.intention(a).startsWith(Appreciations.FAMILLE_INTENTION))
    }

    @Test
    fun le_module_se_montre_au_professeur() {
        assertTrue(Capacites.espacePour(me("prof"), listOf(Droit("notes.saisir", "mes_classes"))).contient(Appreciations.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(Appreciations.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), listOf(Droit("notes.saisir", "mes_classes"))).contient(Appreciations.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        val s = serie(ligne(appr("brouillon")))
        ContratModule.verifier(
            "appreciations",
            mapOf(
                "serie" to { c -> c.serieAppreciations("c1", "p1") },
                "saisie" to { c -> c.saisirAppreciation(Appreciations.corps(s, s.eleves[0], "Texte", false)) },
            ),
        )
    }
}
