package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** « Fiche de rentrée » (socle 4, A8, famille) : décodage, requêtes émises, règles d'écran, droits, contrat. */
class FicheRentreeTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private fun fiche(id: String, annee: String, etat: String, a: String, b: String) =
        """{"id":"$id","annee_scolaire":"$annee","message":"Merci de vérifier.","cloture_prevue_le":"2026-09-15","etat":"$etat","enfants":[{"eleve_id":"e1","prenom":"Léa"},{"eleve_id":"e2","prenom":"Tom"}],"sections":[{"section":"adresse","etat":"$a","remarque":null,"repondue_le":null},{"section":"urgence","etat":"$b","remarque":"Nouveau numéro","repondue_le":null}],"envoyee_le":null}"""

    @Test
    fun lecture_tri_et_resume() = runTest {
        val s = FauxServeur(mapOf("GET /fiche-rentree/mes-fiches" to ReponseHttp(200, "[${fiche("f1", "2025-2026", "envoyee", "inchange", "modifie")},${fiche("f2", "2026-2027", "en_cours", "inchange", "a_faire")}]")))
        val l = FicheRentreeMobile.trier(client(s).mesFichesRentree())
        assertEquals(listOf("f2", "f1"), l.map { it.id })  // la fiche à remplir d'abord
        assertTrue(FicheRentreeMobile.modifiable(l[0]))
        assertFalse(FicheRentreeMobile.modifiable(l[1]))
        assertEquals("Il reste 1 section à confirmer.", FicheRentreeMobile.resumeRestant(l[0]))
        assertFalse(FicheRentreeMobile.peutEnvoyer(l[0]))
        assertEquals("Léa et Tom", FicheRentreeMobile.libelleEnfants(l[0].enfants))
        assertEquals("vos enfants", FicheRentreeMobile.libelleEnfants(emptyList()))
        assertEquals("Léa, Tom et Zoé", FicheRentreeMobile.libelleEnfants(l[0].enfants + EnfantFiche("e3", "Zoé")))
        assertEquals("Ça a changé : Nouveau numéro", FicheRentreeMobile.resumeSection(l[1].sections[1]))
        assertEquals("Sans réponse", FicheRentreeMobile.resumeSection(l[0].sections[1]))
        assertEquals("Votre adresse", FicheRentreeMobile.libelleSection("adresse"))
        assertEquals("Envoyée à l'établissement", FicheRentreeMobile.libelleEtat("envoyee"))
    }

    @Test
    fun remarque_bornee() {
        assertNull(FicheRentreeMobile.modifie("   "))
        assertNull(FicheRentreeMobile.modifie("x".repeat(FicheRentreeMobile.REMARQUE_MAX + 1)))
        assertEquals(ReponseSectionSaisie("modifie", "Nouveau numéro"), FicheRentreeMobile.modifie(" Nouveau numéro "))
        assertEquals(ReponseSectionSaisie("inchange"), FicheRentreeMobile.INCHANGE)
    }

    @Test
    fun repondre_et_envoyer() = runTest {
        val s = FauxServeur(mapOf(
            "PUT /fiche-rentree/mes-fiches/f2/sections/urgence" to ReponseHttp(200, fiche("f2", "2026-2027", "en_cours", "inchange", "inchange")),
            "POST /fiche-rentree/mes-fiches/f2/envoyer" to ReponseHttp(200, fiche("f2", "2026-2027", "envoyee", "inchange", "inchange")),
        ))
        val c = client(s)
        val f = c.repondreSectionFiche("f2", "urgence", FicheRentreeMobile.INCHANGE, "k1")
        assertEquals("""{"etat":"inchange"}""", s.recues.last().corps?.replace(""","remarque":null""", ""))
        assertTrue(FicheRentreeMobile.peutEnvoyer(f))
        assertEquals("envoyee", c.envoyerFicheRentree("f2", "k2").etat)
        assertEquals("fiche-rentree-envoyer:f2", FicheRentreeMobile.intention("envoyer", "f2"))
        // Une remarque corrigée est une autre intention, de la même famille que « rien n'a changé ».
        val cles = listOf(FicheRentreeMobile.INCHANGE, ReponseSectionSaisie("modifie", "a"), ReponseSectionSaisie("modifie", "b"))
            .map { FicheRentreeMobile.intentionRepondre("f2", "adresse", it) }
        assertEquals(3, cles.toSet().size)
        assertTrue(cles.all { it.startsWith(FicheRentreeMobile.familleRepondre("f2", "adresse")) })
    }

    @Test
    fun le_module_se_montre_aux_familles_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(FicheRentreeMobile.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(FicheRentreeMobile.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "fiche_rentree",
            mapOf(
                "liste" to { c -> c.mesFichesRentree() },
                "repondre" to { c -> c.repondreSectionFiche("f1", "adresse", FicheRentreeMobile.INCHANGE) },
                "envoyer" to { c -> c.envoyerFicheRentree("f1") },
            ),
        )
    }
}
